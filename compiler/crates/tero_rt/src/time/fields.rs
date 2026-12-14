use super::{Text, ZONE_AT, compute::SECOND};
use crate::time_parse::Parsed;
use crate::{Platform, Runtime, Stop};
use tero_abi::{TimeField, View, time_kind::*};
use tero_num::time::{
    civil_from_days, days_from_civil, days_in_month, is_leap_year, split_epoch, write_offset,
};

fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(7) + 1
}

fn iso_week(days: i64) -> (i32, i64) {
    let thursday = days + 4 - weekday(days);
    let year = civil_from_days(thursday).0;
    (year, 1 + (thursday - days_from_civil(year, 1, 1)) / 7)
}

impl<P: Platform> Runtime<P> {
    fn field_text(&self, bytes: &[u8], site: i32) -> Result<i64, Stop> {
        let view = self.storage_allocate(1, bytes.len() as u32, site)?;
        self.platform.store_bytes(view.address, bytes);
        Ok(view.pack())
    }

    pub fn time_field(&self, kind: i32, at: u32, field: TimeField, site: i32) -> Result<i64, Stop> {
        use TimeField::*;
        if kind == DURATION {
            let parts = self.duration_at(at);
            let sign = parts
                .iter()
                .find(|n| **n != 0)
                .copied()
                .unwrap_or(0)
                .signum();
            return match field {
                Sign => Ok(sign),
                Blank => Ok(i64::from(sign == 0)),
                _ => parts.get(field as usize).copied().ok_or_else(Stop::corrupt),
            };
        }
        if kind == TIME_ZONE {
            let id = View::unpack(self.platform.load_wide(at + 8) as i64);
            return self.field_text(self.platform.bytes(id.address, id.len), site);
        }
        if field == EpochMilliseconds {
            return Ok(self.plain_ns(at, kind).div_euclid(1_000_000) as i64);
        }
        let offset = if kind == ZONED_DATE_TIME {
            let zone = self.time_zone(at + ZONE_AT as u32)?;
            let seconds = zone.seconds().ok_or_else(Stop::corrupt)?;
            match field {
                TimeZone => {
                    return self
                        .write_value(TIME_ZONE, Parsed::Zone(zone), site)
                        .map(i64::from);
                }
                Offset => {
                    let mut text = Text::new();
                    write_offset(&mut text, seconds).map_err(|_| Stop::corrupt())?;
                    return self.field_text(text.as_bytes(), site);
                }
                OffsetNanoseconds => return Ok(i64::from(seconds) * 1_000_000_000),
                HoursInDay => return Ok(24),
                _ => i128::from(seconds) * SECOND,
            }
        } else {
            0
        };
        let ((year, month, day), (hour, minute, second, nano)) = if kind == MONTH_DAY {
            let [month, day, ..] = self.platform.load(at).to_le_bytes();
            ((1972, month, day), (0, 0, 0, 0))
        } else {
            split_epoch(self.plain_ns(at, kind) + offset)
        };
        let days = days_from_civil(year, month, day);
        Ok(match field {
            Year => year.into(),
            Month => month.into(),
            Day => day.into(),
            DayOfWeek => weekday(days),
            DayOfYear => days - days_from_civil(year, 1, 1) + 1,
            WeekOfYear => iso_week(days).1,
            YearOfWeek => iso_week(days).0.into(),
            DaysInWeek => 7,
            DaysInMonth => days_in_month(year, month).ok_or_else(Stop::corrupt)?.into(),
            DaysInYear => {
                if is_leap_year(year) {
                    366
                } else {
                    365
                }
            }
            MonthsInYear => 12,
            InLeapYear => is_leap_year(year).into(),
            MonthCode => {
                return self.field_text(&[b'M', b'0' + month / 10, b'0' + month % 10], site);
            }
            Hour => hour.into(),
            Minute => minute.into(),
            Second => second.into(),
            Millisecond => (nano / 1_000_000).into(),
            Microsecond => (nano / 1000 % 1000).into(),
            Nanosecond => (nano % 1000).into(),
            _ => return Err(Stop::corrupt()),
        })
    }
}
