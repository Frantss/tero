use core::fmt::{self, Write};

use crate::calendar::{NANOSECONDS_PER_DAY, civil_from_days};
use crate::{CalendarDate, DurationValue, TimeOfDay, TimeValue};

const NANOSECONDS_PER_SECOND: i128 = 1_000_000_000;
const NANOSECONDS_PER_MINUTE: i128 = 60 * NANOSECONDS_PER_SECOND;

fn write_year(out: &mut impl Write, year: i32) -> fmt::Result {
    if (0..=9999).contains(&year) {
        write!(out, "{year:04}")
    } else {
        write!(out, "{year:+07}")
    }
}

fn write_fraction(out: &mut impl Write, nanosecond: u32) -> fmt::Result {
    if nanosecond == 0 {
        return Ok(());
    }
    let mut digits = [b'0'; 9];
    let mut rest = nanosecond;
    for slot in digits.iter_mut().rev() {
        *slot = b'0' + (rest % 10) as u8;
        rest /= 10;
    }
    let used = digits
        .iter()
        .rposition(|digit| *digit != b'0')
        .map_or(0, |last| last + 1);
    out.write_char('.')?;
    for digit in &digits[..used] {
        out.write_char(char::from(*digit))?;
    }
    Ok(())
}

pub fn write_date(out: &mut impl Write, date: &CalendarDate) -> fmt::Result {
    write_year(out, date.year)?;
    write!(out, "-{:02}-{:02}", date.month, date.day)
}

pub fn write_time(out: &mut impl Write, time: &TimeOfDay) -> fmt::Result {
    write!(
        out,
        "{:02}:{:02}:{:02}",
        time.hour, time.minute, time.second
    )?;
    write_fraction(out, time.nanosecond)
}

pub fn write_date_time(out: &mut impl Write, date: &CalendarDate, time: &TimeOfDay) -> fmt::Result {
    write_date(out, date)?;
    out.write_char('T')?;
    write_time(out, time)
}

pub fn write_year_month(out: &mut impl Write, year: i32, month: u8) -> fmt::Result {
    write_year(out, year)?;
    write!(out, "-{month:02}")
}

pub fn write_month_day(out: &mut impl Write, month: u8, day: u8) -> fmt::Result {
    write!(out, "{month:02}-{day:02}")
}

fn split_epoch(epoch_nanoseconds: i128) -> (CalendarDate, TimeOfDay) {
    let days = epoch_nanoseconds.div_euclid(NANOSECONDS_PER_DAY);
    let within_day = epoch_nanoseconds.rem_euclid(NANOSECONDS_PER_DAY);
    let (year, month, day) = civil_from_days(days as i64);
    let seconds = within_day / NANOSECONDS_PER_SECOND;
    (
        CalendarDate { year, month, day },
        TimeOfDay {
            hour: (seconds / 3600) as u8,
            minute: (seconds / 60 % 60) as u8,
            second: (seconds % 60) as u8,
            nanosecond: (within_day % NANOSECONDS_PER_SECOND) as u32,
        },
    )
}

pub fn write_instant(out: &mut impl Write, epoch_nanoseconds: i128) -> fmt::Result {
    let (date, time) = split_epoch(epoch_nanoseconds);
    write_date_time(out, &date, &time)?;
    out.write_char('Z')
}

fn write_offset(out: &mut impl Write, offset_seconds: i32) -> fmt::Result {
    let nanoseconds = i128::from(offset_seconds) * NANOSECONDS_PER_SECOND;
    let half = NANOSECONDS_PER_MINUTE / 2;
    let rounded_minutes = if nanoseconds >= 0 {
        (nanoseconds + half) / NANOSECONDS_PER_MINUTE
    } else {
        -((-nanoseconds + half) / NANOSECONDS_PER_MINUTE)
    };
    let sign = if rounded_minutes < 0 { '-' } else { '+' };
    let magnitude = rounded_minutes.abs();
    write!(out, "{sign}{:02}:{:02}", magnitude / 60, magnitude % 60)
}

pub fn write_zoned_date_time(
    out: &mut impl Write,
    epoch_nanoseconds: i128,
    offset_seconds: i32,
    zone: &str,
) -> fmt::Result {
    let local = epoch_nanoseconds + i128::from(offset_seconds) * NANOSECONDS_PER_SECOND;
    let (date, time) = split_epoch(local);
    write_date_time(out, &date, &time)?;
    write_offset(out, offset_seconds)?;
    write!(out, "[{zone}]")
}

pub fn write_duration(out: &mut impl Write, duration: &DurationValue) -> fmt::Result {
    let fields = [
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
    ];
    if fields.iter().any(|field| *field < 0) {
        out.write_char('-')?;
    }
    out.write_char('P')?;
    let date_units = [
        (duration.years, 'Y'),
        (duration.months, 'M'),
        (duration.weeks, 'W'),
        (duration.days, 'D'),
    ];
    for (count, unit) in date_units {
        if count != 0 {
            write!(out, "{}{unit}", count.unsigned_abs())?;
        }
    }
    let sub_minute = i128::from(duration.seconds).abs() * NANOSECONDS_PER_SECOND
        + i128::from(duration.milliseconds).abs() * 1_000_000
        + i128::from(duration.microseconds).abs() * 1_000
        + i128::from(duration.nanoseconds).abs();
    let minutes_and_higher_zero = fields[..6].iter().all(|field| *field == 0);
    let writes_seconds = sub_minute != 0 || minutes_and_higher_zero;
    if duration.hours == 0 && duration.minutes == 0 && !writes_seconds {
        return Ok(());
    }
    out.write_char('T')?;
    if duration.hours != 0 {
        write!(out, "{}H", duration.hours.unsigned_abs())?;
    }
    if duration.minutes != 0 {
        write!(out, "{}M", duration.minutes.unsigned_abs())?;
    }
    if writes_seconds {
        write!(out, "{}", sub_minute / NANOSECONDS_PER_SECOND)?;
        write_fraction(out, (sub_minute % NANOSECONDS_PER_SECOND) as u32)?;
        out.write_char('S')?;
    }
    Ok(())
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
