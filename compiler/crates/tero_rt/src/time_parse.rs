use ixdtf::parsers::{IsoDurationParser, IxdtfParser, TimeZoneParser};
use ixdtf::records::{Fraction, TimeDurationRecord, TimeZoneRecord, UtcOffsetRecordOrZ};
use tero_abi::time_kind::*;
use tero_num::time::{NANOSECONDS_PER_DAY as DAY, days_from_civil, days_in_month};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Zone {
    Utc,
    Fixed(i32),
    Named,
}

impl Zone {
    pub fn seconds(self) -> Option<i32> {
        match self {
            Self::Utc => Some(0),
            Self::Fixed(offset) => Some(offset),
            Self::Named => None,
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Duration([i64; 10]),
    Zone(Zone),
    Plain(i128),
    Zoned(i128, Zone),
    NeedsRules,
}

fn fraction(value: Option<Fraction>) -> Option<i128> {
    match value {
        None => Some(0),
        Some(f) => f.to_nanoseconds().map(i128::from),
    }
}

fn duration(input: &[u8]) -> Option<Parsed> {
    let record = IsoDurationParser::<ixdtf::encoding::Utf8>::from_utf8(input)
        .parse()
        .ok()?;
    let mut fields = [0; 10];
    if let Some(d) = record.date {
        fields[..4].copy_from_slice(&[
            d.years.into(),
            d.months.into(),
            d.weeks.into(),
            d.days.try_into().ok()?,
        ]);
    }
    if let Some(t) = record.time {
        let (h, m, s, ns) = match t {
            TimeDurationRecord::Hours { hours, fraction: f } => (hours, 0, 0, fraction(f)? * 3600),
            TimeDurationRecord::Minutes {
                hours,
                minutes,
                fraction: f,
            } => (hours, minutes, 0, fraction(f)? * 60),
            TimeDurationRecord::Seconds {
                hours,
                minutes,
                seconds,
                fraction: f,
            } => (hours, minutes, seconds, fraction(f)?),
        };
        fields[4] = h.try_into().ok()?;
        fields[5] = (i128::from(m) + ns / 60_000_000_000).try_into().ok()?;
        fields[6] = (i128::from(s) + ns / 1_000_000_000 % 60).try_into().ok()?;
        fields[7] = (ns / 1_000_000 % 1000) as i64;
        fields[8] = (ns / 1000 % 1000) as i64;
        fields[9] = (ns % 1000) as i64;
    }
    Some(Parsed::Duration(fields.map(|n| n * record.sign as i64)))
}

fn zone(z: TimeZoneRecord<'_, ixdtf::encoding::Utf8>) -> Option<Zone> {
    Some(match z {
        TimeZoneRecord::Name(n) if n.eq_ignore_ascii_case(b"UTC") => Zone::Utc,
        TimeZoneRecord::Name(_) => Zone::Named,
        TimeZoneRecord::Offset(o) => {
            Zone::Fixed(o.sign as i32 * (i32::from(o.hour) * 3600 + i32::from(o.minute) * 60))
        }
        _ => return None,
    })
}

pub fn parse(kind: i32, input: &[u8]) -> Option<Parsed> {
    if kind == DURATION {
        return duration(input);
    }
    if kind == TIME_ZONE {
        let z = TimeZoneParser::from_utf8(input).parse_identifier().ok()?;
        return Some(Parsed::Zone(zone(z)?));
    }
    let mut parser = IxdtfParser::from_utf8(input);
    let r = match kind {
        TIME => parser.parse_time(),
        YEAR_MONTH => parser.parse_year_month(),
        MONTH_DAY => parser.parse_month_day(),
        _ => parser.parse(),
    }
    .ok()?;
    if r.calendar
        .is_some_and(|c| !c.eq_ignore_ascii_case(b"iso8601"))
    {
        return None;
    }
    let mut ns = 0;
    if kind != TIME {
        let d = r.date?;
        let y = if kind == MONTH_DAY { 1972 } else { d.year };
        let day = if kind == YEAR_MONTH { 1 } else { d.day };
        if !(1..=days_in_month(y, d.month)?).contains(&day) {
            return None;
        }
        ns = i128::from(days_from_civil(y, d.month, day)) * DAY;
    }
    if let Some(t) = r.time {
        let time =
            (i128::from(t.hour) * 3600 + i128::from(t.minute) * 60 + i128::from(t.second.min(59)))
                * 1_000_000_000
                + fraction(t.fraction)?;
        if !matches!(kind, DATE | YEAR_MONTH | MONTH_DAY) {
            ns += time;
        }
    } else if matches!(kind, TIME | INSTANT) {
        return None;
    }
    if !matches!(kind, INSTANT | ZONED_DATE_TIME) {
        if matches!(r.offset, Some(UtcOffsetRecordOrZ::Z)) {
            return None;
        }
        return Some(Parsed::Plain(ns));
    }
    let zone = if kind == ZONED_DATE_TIME {
        let z = zone(r.tz?.tz)?;
        if z == Zone::Named {
            return Some(Parsed::NeedsRules);
        }
        Some(z)
    } else {
        None
    };
    let offset = match r.offset {
        Some(UtcOffsetRecordOrZ::Z) => 0,
        Some(UtcOffsetRecordOrZ::Offset(o)) => {
            let seconds = i128::from(o.hour()) * 3600
                + i128::from(o.minute()) * 60
                + i128::from(o.second().unwrap_or(0));
            let offset = o.sign() as i128 * (seconds * 1_000_000_000 + fraction(o.fraction())?);
            if let Some(z) = zone
                && offset != i128::from(z.seconds()?) * 1_000_000_000
            {
                return None;
            }
            offset
        }
        None => i128::from(zone?.seconds()?) * 1_000_000_000,
    };
    Some(match zone {
        Some(z) => Parsed::Zoned(ns - offset, z),
        None => Parsed::Plain(ns - offset),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn from_uses_iso_dates_offsets_and_nanoseconds() {
        assert_eq!(parse(DATE, b"2023-02-29"), None, "[prelude.time.from]");
        assert_eq!(
            parse(INSTANT, b"1970-01-01T00:59:59.999999999+01:00"),
            Some(Parsed::Plain(-1)),
            "[prelude.time.range]"
        );
        assert_eq!(
            parse(ZONED_DATE_TIME, b"1970-01-01T02:00+01:00[UTC]"),
            None,
            "[prelude.zoned.from]"
        );
        assert_eq!(
            parse(ZONED_DATE_TIME, b"1970-01-01T02:00[+02:00]"),
            Some(Parsed::Zoned(0, Zone::Fixed(7200))),
            "[prelude.time_zone.offset]"
        );
        assert_eq!(
            parse(DURATION, b"-PT1.25H"),
            Some(Parsed::Duration([0, 0, 0, 0, -1, -15, 0, 0, 0, 0])),
            "[prelude.time.from]"
        );
    }
}
