use super::{ZONE_AT, date_parts, duration_fields, epoch_nanoseconds, time_parts};
use crate::time_parse::{self as parse, Parsed, Zone};
use crate::{Platform, Runtime, Stop};
use tero_abi::{InternalError, TIME_ZONE_NAMED, TIME_ZONE_OFFSET, TimeOp, View, time_kind::*};
use tero_num::time::{NANOSECONDS_PER_DAY as DAY, days_from_civil, days_in_month, split_epoch};

pub(super) const SECOND: i128 = 1_000_000_000;
const LIMIT: i128 = 100_000_000 * DAY;
const UNITS: [i128; 7] = [DAY, 3600 * SECOND, 60 * SECOND, SECOND, 1_000_000, 1000, 1];
type Duration = [i64; 10];

pub(crate) fn total(d: Duration) -> i128 {
    d[3..]
        .iter()
        .zip(UNITS)
        .map(|(n, u)| i128::from(*n) * u)
        .sum()
}
fn valid(d: Duration) -> bool {
    d[..3].iter().all(|n| n.unsigned_abs() < 1 << 32) && total(d).abs() < (1 << 53) * SECOND
}
fn largest(d: Duration) -> usize {
    d[3..].iter().position(|n| *n != 0).unwrap_or(6)
}
fn balance(mut ns: i128, largest: usize) -> Option<Duration> {
    let mut fields = [0; 10];
    for (index, unit) in UNITS.into_iter().enumerate().skip(largest) {
        fields[3 + index] = (ns / unit).try_into().ok()?;
        ns %= unit;
    }
    Some(fields)
}
fn add_date(ns: i128, d: Duration, truncate: bool) -> Option<i128> {
    let ((year, month, day), _) = split_epoch(ns);
    let months = (i64::from(year) + d[0]) * 12 + i64::from(month) - 1 + d[1];
    let year = months.div_euclid(12).try_into().ok()?;
    let month = months.rem_euclid(12) as u8 + 1;
    let day = day.min(days_in_month(year, month)?);
    let shift = total(d);
    Some(
        (i128::from(days_from_civil(year, month, day)) + i128::from(d[2]) * 7) * DAY
            + ns.rem_euclid(DAY)
            + if truncate { shift / DAY * DAY } else { shift },
    )
}
fn day_ns(y: i32, m: u8, d: u8) -> i128 {
    i128::from(days_from_civil(y, m, d)) * DAY
}
fn within(kind: i32, ns: i128) -> bool {
    match kind {
        ZONED_DATE_TIME | INSTANT => ns.abs() <= LIMIT,
        DATE_TIME => ns.abs() < LIMIT + DAY,
        YEAR_MONTH => ns >= day_ns(-271821, 4, 1) && ns < LIMIT + DAY,
        _ => (-LIMIT - DAY..LIMIT + DAY).contains(&ns),
    }
}
fn zone_rules() -> Stop {
    Stop::Internal(InternalError::ZoneRules)
}

impl<P: Platform> Runtime<P> {
    pub(super) fn time_zone(&self, at: u32) -> Result<Zone, Stop> {
        if self.platform.load(at) == TIME_ZONE_OFFSET {
            return Ok(Zone::Fixed(self.platform.load(at + 4) as i32));
        }
        let name = View::unpack(self.platform.load_wide(at + 8) as i64);
        if self
            .platform
            .bytes(name.address, name.len)
            .eq_ignore_ascii_case(b"UTC")
        {
            Ok(Zone::Utc)
        } else {
            Err(zone_rules())
        }
    }
    fn store_zone(&self, at: u32, zone: Zone, site: i32) -> Result<(), Stop> {
        let offset = zone.seconds().ok_or_else(zone_rules)?;
        let mut text = super::Text::new();
        let name = if zone == Zone::Utc {
            b"UTC".as_slice()
        } else {
            tero_num::time::write_offset(&mut text, offset).map_err(|_| Stop::corrupt())?;
            text.as_bytes()
        };
        let view = self.storage_allocate(1, name.len() as u32, site)?;
        self.platform.store_bytes(view.address, name);
        self.platform.store(
            at,
            if zone == Zone::Utc {
                TIME_ZONE_NAMED
            } else {
                TIME_ZONE_OFFSET
            },
        );
        self.platform.store(at + 4, offset as u32);
        self.platform.store_wide(at + 8, view.pack() as u64);
        Ok(())
    }

    pub(super) fn plain_ns(&self, at: u32, kind: i32) -> i128 {
        let p = &self.platform;
        if matches!(kind, INSTANT | ZONED_DATE_TIME) {
            return epoch_nanoseconds(p.bytes(at, 16));
        }
        let date = if kind == TIME {
            0
        } else {
            let (y, m, d) = date_parts(p.bytes(at, 8), 0);
            day_ns(y, m, if kind == YEAR_MONTH { 1 } else { d })
        };
        if !matches!(kind, TIME | DATE_TIME) {
            return date;
        }
        let (h, m, s, ns) = time_parts(p.bytes(at + if kind == DATE_TIME { 8 } else { 0 }, 8), 0);
        date + (i128::from(h) * 3600 + i128::from(m) * 60 + i128::from(s)) * SECOND + i128::from(ns)
    }
    pub(crate) fn duration_at(&self, at: u32) -> Duration {
        duration_fields(self.platform.bytes(at, 80))
    }

    pub(super) fn write_value(&self, kind: i32, value: Parsed, site: i32) -> Result<u32, Stop> {
        match value {
            Parsed::NeedsRules | Parsed::Zone(Zone::Named) => return Err(zone_rules()),
            Parsed::Duration(d) if !valid(d) => return Ok(0),
            Parsed::Plain(ns) | Parsed::Zoned(ns, _) if !within(kind, ns) => return Ok(0),
            _ => {}
        }
        let size = super::record_size(kind).ok_or_else(Stop::corrupt)?;
        let at = self.allocate_block(size as u32, site)?;
        let p = &self.platform;
        match value {
            Parsed::Duration(d) => {
                for (i, n) in d.into_iter().enumerate() {
                    p.store_wide(at + i as u32 * 8, n as u64);
                }
            }
            Parsed::Zone(z) => self.store_zone(at, z, site)?,
            Parsed::Zoned(ns, _) | Parsed::Plain(ns)
                if matches!(kind, INSTANT | ZONED_DATE_TIME) =>
            {
                p.store_wide(at, ns.div_euclid(SECOND) as u64);
                p.store_wide(at + 8, ns.rem_euclid(SECOND) as u64);
                if let Parsed::Zoned(_, z) = value {
                    self.store_zone(at + ZONE_AT as u32, z, site)?;
                }
            }
            Parsed::Plain(ns) => {
                let ((y, m, d), (h, min, s, nano)) = split_epoch(ns);
                if kind == MONTH_DAY {
                    p.store(at, u32::from_le_bytes([m, d, 0, 0]));
                } else if kind != TIME {
                    p.store(at, y as u32);
                    p.store(
                        at + 4,
                        u32::from_le_bytes([m, if kind == YEAR_MONTH { 0 } else { d }, 0, 0]),
                    );
                }
                if matches!(kind, TIME | DATE_TIME) {
                    let time = at + if kind == DATE_TIME { 8 } else { 0 };
                    p.store(time, nano);
                    p.store(time + 4, u32::from_le_bytes([h, min, s, 0]));
                }
            }
            _ => return Err(Stop::corrupt()),
        }
        Ok(at)
    }

    pub fn time_op(&self, op: TimeOp, a: i64, b: i64, c: u32, site: i32) -> Result<u32, Stop> {
        use TimeOp::*;
        let left = a as u32;
        let right = b as u32;
        let plain = |kind, ns| self.write_value(kind, Parsed::Plain(ns), site);
        let duration = |d: Option<Duration>| match d {
            Some(d) => self.write_value(DURATION, Parsed::Duration(d), site),
            None => Ok(0),
        };
        let zoned = |ns, z| self.write_value(ZONED_DATE_TIME, Parsed::Zoned(ns, z), site);
        let read = |kind| self.plain_ns(left, kind);
        let zone = || self.time_zone(left + ZONE_AT as u32);
        let local = || {
            read(INSTANT)
                + i128::from(self.platform.load(left + ZONE_AT as u32 + 4) as i32) * SECOND
        };
        let subtract = matches!(
            op,
            DateSubtract
                | TimeSubtract
                | DateTimeSubtract
                | YearMonthSubtract
                | InstantSubtract
                | ZonedDateTimeSubtract
                | DurationSubtract
        );
        let signed = || -> Option<Duration> {
            let mut d = self.duration_at(right);
            if subtract {
                for n in &mut d {
                    *n = n.checked_neg()?;
                }
            }
            Some(d)
        };
        match op {
            InstantFrom | ZonedDateTimeFrom | DateTimeFrom | DateFrom | TimeFrom | DurationFrom
            | TimeZoneFrom | YearMonthFrom | MonthDayFrom => {
                let kind = match op {
                    InstantFrom => INSTANT,
                    ZonedDateTimeFrom => ZONED_DATE_TIME,
                    DateTimeFrom => DATE_TIME,
                    DateFrom => DATE,
                    TimeFrom => TIME,
                    DurationFrom => DURATION,
                    TimeZoneFrom => TIME_ZONE,
                    YearMonthFrom => YEAR_MONTH,
                    _ => MONTH_DAY,
                };
                let view = View::unpack(a);
                let Some(value) = parse::parse(kind, self.platform.bytes(view.address, view.len))
                else {
                    return Ok(0);
                };
                self.write_value(kind, value, site)
            }
            DurationYears | DurationMonths | DurationWeeks | DurationDays | DurationHours
            | DurationMinutes | DurationSeconds | DurationMilliseconds | DurationMicroseconds
            | DurationNanoseconds => {
                let mut d = [0; 10];
                d[(op as usize) - (DurationYears as usize)] = a;
                duration(Some(d))
            }
            DurationAdd | DurationSubtract => {
                let x = self.duration_at(left);
                let Some(y) = signed() else {
                    return Ok(0);
                };
                if x[..3] != [0; 3] || y[..3] != [0; 3] {
                    return Ok(0);
                }
                duration(balance(total(x) + total(y), largest(x).min(largest(y))))
            }
            DurationAbs | DurationNegated => {
                let mut d = self.duration_at(left);
                for n in &mut d {
                    if op == DurationNegated || *n < 0 {
                        let Some(v) = n.checked_neg() else {
                            return Ok(0);
                        };
                        *n = v;
                    }
                }
                duration(Some(d))
            }
            DateAdd
            | DateSubtract
            | TimeAdd
            | TimeSubtract
            | DateTimeAdd
            | DateTimeSubtract
            | YearMonthAdd
            | YearMonthSubtract
            | InstantAdd
            | InstantSubtract
            | ZonedDateTimeAdd
            | ZonedDateTimeSubtract => {
                let Some(d) = signed() else {
                    return Ok(0);
                };
                match op {
                    InstantAdd | InstantSubtract => {
                        if d[..4] != [0; 4] {
                            return Ok(0);
                        }
                        plain(INSTANT, read(INSTANT) + total(d))
                    }
                    TimeAdd | TimeSubtract => plain(TIME, (read(TIME) + total(d)).rem_euclid(DAY)),
                    ZonedDateTimeAdd | ZonedDateTimeSubtract => {
                        let z = zone()?;
                        let Some(ns) = add_date(local(), d, false) else {
                            return Ok(0);
                        };
                        zoned(
                            ns - i128::from(z.seconds().ok_or_else(zone_rules)?) * SECOND,
                            z,
                        )
                    }
                    _ => {
                        let kind = match op {
                            DateAdd | DateSubtract => DATE,
                            YearMonthAdd | YearMonthSubtract => YEAR_MONTH,
                            _ => DATE_TIME,
                        };
                        let mut base = read(kind);
                        if kind == YEAR_MONTH && d.iter().any(|v| *v < 0) {
                            let ((y, m, _), _) = split_epoch(base);
                            base += i128::from(days_in_month(y, m).ok_or_else(Stop::corrupt)? - 1)
                                * DAY;
                        }
                        match add_date(base, d, kind != DATE_TIME) {
                            Some(ns) => plain(kind, ns),
                            None => Ok(0),
                        }
                    }
                }
            }
            DateUntil | DateSince | TimeUntil | TimeSince | DateTimeUntil | DateTimeSince
            | InstantUntil | InstantSince | ZonedDateTimeUntil | ZonedDateTimeSince
            | YearMonthUntil | YearMonthSince => {
                let (kind, unit) = match op {
                    DateUntil | DateSince => (DATE, 0),
                    TimeUntil | TimeSince => (TIME, 1),
                    DateTimeUntil | DateTimeSince => (DATE_TIME, 0),
                    ZonedDateTimeUntil | ZonedDateTimeSince => (INSTANT, 1),
                    YearMonthUntil | YearMonthSince => (YEAR_MONTH, 0),
                    _ => (INSTANT, 3),
                };
                let since = matches!(
                    op,
                    DateSince
                        | TimeSince
                        | DateTimeSince
                        | InstantSince
                        | ZonedDateTimeSince
                        | YearMonthSince
                );
                let x = read(kind);
                let y = self.plain_ns(right, kind);
                if kind == YEAR_MONTH {
                    let months = |ns| {
                        let ((y, m, _), _) = split_epoch(ns);
                        i64::from(y) * 12 + i64::from(m)
                    };
                    let delta = (months(y) - months(x)) * if since { -1 } else { 1 };
                    let mut d = [0; 10];
                    d[0] = delta / 12;
                    d[1] = delta % 12;
                    return duration(Some(d));
                }
                duration(balance(if since { x - y } else { y - x }, unit))
            }
            DateToDateTime => plain(DATE_TIME, read(DATE) + self.plain_ns(right, TIME)),
            DateToYearMonth => plain(YEAR_MONTH, read(DATE)),
            DateToMonthDay => plain(MONTH_DAY, read(DATE)),
            DateTimeToDate => plain(DATE, read(DATE_TIME)),
            DateTimeToTime => plain(TIME, read(DATE_TIME)),
            DateToZonedDateTime
            | DateTimeToZonedDateTime
            | InstantToZonedDateTime
            | ZonedDateTimeWithTimeZone => {
                let z = self.time_zone(right)?;
                let shift = i128::from(z.seconds().ok_or_else(zone_rules)?) * SECOND;
                let ns = match op {
                    DateToZonedDateTime => read(DATE) + self.plain_ns(c, TIME) - shift,
                    DateTimeToZonedDateTime => read(DATE_TIME) - shift,
                    _ => read(INSTANT),
                };
                zoned(ns, z)
            }
            ZonedDateTimeToInstant => plain(INSTANT, read(INSTANT)),
            ZonedDateTimeToDate => plain(DATE, local()),
            ZonedDateTimeToTime => plain(TIME, local()),
            ZonedDateTimeToDateTime => plain(DATE_TIME, local()),
            ZonedDateTimeStartOfDay => zoned(read(INSTANT) - local().rem_euclid(DAY), zone()?),
            InstantFromEpochMilliseconds => plain(INSTANT, i128::from(a) * 1_000_000),
            YearMonthToDate | MonthDayToDate => {
                let (year, month, day) = if op == YearMonthToDate {
                    let ((y, m, _), _) = split_epoch(read(YEAR_MONTH));
                    (y, m, b)
                } else {
                    let Ok(year) = i32::try_from(b) else {
                        return Ok(0);
                    };
                    let md = self.platform.bytes(left, 2);
                    (year, md[0], i64::from(md[1]))
                };
                let max = days_in_month(year, month).ok_or_else(Stop::corrupt)?;
                plain(
                    DATE,
                    day_ns(year, month, day.clamp(1, i64::from(max)) as u8),
                )
            }
            ClockInstant => plain(INSTANT, i128::from(a)),
            ClockDate | ClockTime | ClockDateTime | ClockZonedDateTime => {
                let z = self.time_zone(right)?;
                if op == ClockZonedDateTime {
                    return zoned(i128::from(a), z);
                }
                let ns = i128::from(a) + i128::from(z.seconds().ok_or_else(zone_rules)?) * SECOND;
                plain(
                    match op {
                        ClockDate => DATE,
                        ClockTime => TIME,
                        _ => DATE_TIME,
                    },
                    ns,
                )
            }
        }
    }
}
