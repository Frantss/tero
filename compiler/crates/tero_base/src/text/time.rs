use core::fmt::{self, Write};

use tero_num::time as parts;

use crate::{CalendarDate, DurationValue, TimeOfDay, TimeValue};

pub fn write_date(out: &mut impl Write, date: &CalendarDate) -> fmt::Result {
    parts::write_date(out, date.year, date.month, date.day)
}

pub fn write_time(out: &mut impl Write, time: &TimeOfDay) -> fmt::Result {
    parts::write_time(out, time.hour, time.minute, time.second, time.nanosecond)
}

pub fn write_date_time(out: &mut impl Write, date: &CalendarDate, time: &TimeOfDay) -> fmt::Result {
    parts::write_date_time(
        out,
        (date.year, date.month, date.day),
        (time.hour, time.minute, time.second, time.nanosecond),
    )
}

pub fn write_year_month(out: &mut impl Write, year: i32, month: u8) -> fmt::Result {
    parts::write_year_month(out, year, month)
}

pub fn write_month_day(out: &mut impl Write, month: u8, day: u8) -> fmt::Result {
    parts::write_month_day(out, month, day)
}

pub fn write_instant(out: &mut impl Write, epoch_nanoseconds: i128) -> fmt::Result {
    parts::write_instant(out, epoch_nanoseconds)
}

pub fn write_zoned_date_time(
    out: &mut impl Write,
    epoch_nanoseconds: i128,
    offset_seconds: i32,
    zone: &str,
) -> fmt::Result {
    parts::write_zoned_date_time(out, epoch_nanoseconds, offset_seconds, zone)
}

pub fn write_duration(out: &mut impl Write, duration: &DurationValue) -> fmt::Result {
    parts::write_duration(
        out,
        [
            duration.years,
            duration.months,
            duration.weeks,
            duration.days,
            duration.hours,
            duration.minutes,
            duration.seconds,
            duration.milliseconds,
            duration.microseconds,
            duration.nanoseconds,
        ],
    )
}

pub fn write_time_value(out: &mut impl Write, value: &TimeValue) -> fmt::Result {
    match value {
        TimeValue::Instant { epoch_nanoseconds } => write_instant(out, *epoch_nanoseconds),
        TimeValue::ZonedDateTime {
            epoch_nanoseconds,
            offset_seconds,
            zone,
        } => write_zoned_date_time(out, *epoch_nanoseconds, *offset_seconds, zone),
        TimeValue::DateTime(date, time) => write_date_time(out, date, time),
        TimeValue::Date(date) => write_date(out, date),
        TimeValue::Time(time) => write_time(out, time),
        TimeValue::YearMonth { year, month } => write_year_month(out, *year, *month),
        TimeValue::MonthDay { month, day } => write_month_day(out, *month, *day),
        TimeValue::Duration(duration) => write_duration(out, duration),
        TimeValue::TimeZone(zone) => out.write_str(zone),
    }
}
