use core::fmt::{self, Write};

pub const NANOSECONDS_PER_DAY: i128 = 86_400_000_000_000;
const NANOSECONDS_PER_SECOND: i128 = 1_000_000_000;
const NANOSECONDS_PER_MINUTE: i128 = 60 * NANOSECONDS_PER_SECOND;

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u8) -> Option<u8> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 if is_leap_year(year) => Some(29),
        2 => Some(28),
        _ => None,
    }
}

pub fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month = i64::from(month);
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

pub fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u8;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    } as u8;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year as i32, month, day)
}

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

pub fn write_date(out: &mut impl Write, year: i32, month: u8, day: u8) -> fmt::Result {
    write_year(out, year)?;
    write!(out, "-{month:02}-{day:02}")
}

pub fn write_time(
    out: &mut impl Write,
    hour: u8,
    minute: u8,
    second: u8,
    nanosecond: u32,
) -> fmt::Result {
    write!(out, "{hour:02}:{minute:02}:{second:02}")?;
    write_fraction(out, nanosecond)
}

pub fn write_year_month(out: &mut impl Write, year: i32, month: u8) -> fmt::Result {
    write_year(out, year)?;
    write!(out, "-{month:02}")
}

pub fn write_month_day(out: &mut impl Write, month: u8, day: u8) -> fmt::Result {
    write!(out, "{month:02}-{day:02}")
}

pub type DateParts = (i32, u8, u8);
pub type TimeParts = (u8, u8, u8, u32);

pub fn split_epoch(epoch_nanoseconds: i128) -> (DateParts, TimeParts) {
    let days = epoch_nanoseconds.div_euclid(NANOSECONDS_PER_DAY);
    let within_day = epoch_nanoseconds.rem_euclid(NANOSECONDS_PER_DAY);
    let date = civil_from_days(days as i64);
    let seconds = within_day / NANOSECONDS_PER_SECOND;
    (
        date,
        (
            (seconds / 3600) as u8,
            (seconds / 60 % 60) as u8,
            (seconds % 60) as u8,
            (within_day % NANOSECONDS_PER_SECOND) as u32,
        ),
    )
}

pub fn write_date_time(out: &mut impl Write, date: DateParts, time: TimeParts) -> fmt::Result {
    write_date(out, date.0, date.1, date.2)?;
    out.write_char('T')?;
    write_time(out, time.0, time.1, time.2, time.3)
}

pub fn write_instant(out: &mut impl Write, epoch_nanoseconds: i128) -> fmt::Result {
    let (date, time) = split_epoch(epoch_nanoseconds);
    write_date_time(out, date, time)?;
    out.write_char('Z')
}

pub fn write_offset(out: &mut impl Write, offset_seconds: i32) -> fmt::Result {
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

pub fn write_zoned_date_time_head(
    out: &mut impl Write,
    epoch_nanoseconds: i128,
    offset_seconds: i32,
) -> fmt::Result {
    let local = epoch_nanoseconds + i128::from(offset_seconds) * NANOSECONDS_PER_SECOND;
    let (date, time) = split_epoch(local);
    write_date_time(out, date, time)?;
    write_offset(out, offset_seconds)
}

pub fn write_zoned_date_time(
    out: &mut impl Write,
    epoch_nanoseconds: i128,
    offset_seconds: i32,
    zone: &str,
) -> fmt::Result {
    write_zoned_date_time_head(out, epoch_nanoseconds, offset_seconds)?;
    write!(out, "[{zone}]")
}

pub fn write_duration(out: &mut impl Write, fields: [i64; 10]) -> fmt::Result {
    let [
        years,
        months,
        weeks,
        days,
        hours,
        minutes,
        seconds,
        milliseconds,
        microseconds,
        nanoseconds,
    ] = fields;
    if fields.iter().any(|field| *field < 0) {
        out.write_char('-')?;
    }
    out.write_char('P')?;
    let date_units = [(years, 'Y'), (months, 'M'), (weeks, 'W'), (days, 'D')];
    for (count, unit) in date_units {
        if count != 0 {
            write!(out, "{}{unit}", count.unsigned_abs())?;
        }
    }
    let sub_minute = i128::from(seconds).abs() * NANOSECONDS_PER_SECOND
        + i128::from(milliseconds).abs() * 1_000_000
        + i128::from(microseconds).abs() * 1_000
        + i128::from(nanoseconds).abs();
    let minutes_and_higher_zero = fields[..6].iter().all(|field| *field == 0);
    let writes_seconds = sub_minute != 0 || minutes_and_higher_zero;
    if hours == 0 && minutes == 0 && !writes_seconds {
        return Ok(());
    }
    out.write_char('T')?;
    if hours != 0 {
        write!(out, "{}H", hours.unsigned_abs())?;
    }
    if minutes != 0 {
        write!(out, "{}M", minutes.unsigned_abs())?;
    }
    if writes_seconds {
        write!(out, "{}", sub_minute / NANOSECONDS_PER_SECOND)?;
        write_fraction(out, (sub_minute % NANOSECONDS_PER_SECOND) as u32)?;
        out.write_char('S')?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(write: impl FnOnce(&mut String) -> fmt::Result) -> String {
        let mut out = String::new();
        write(&mut out).expect("text");
        out
    }

    #[test]
    fn an_instant_is_written_in_utc() {
        assert_eq!(shown(|out| write_instant(out, 0)), "1970-01-01T00:00:00Z");
        assert_eq!(
            shown(|out| write_instant(out, -1)),
            "1969-12-31T23:59:59.999999999Z"
        );
    }

    #[test]
    fn a_zoned_date_time_writes_local_fields_the_offset_and_the_zone() {
        assert_eq!(
            shown(|out| write_zoned_date_time(out, 0, 3_600, "Europe/Madrid")),
            "1970-01-01T01:00:00+01:00[Europe/Madrid]"
        );
    }

    #[test]
    fn durations_write_units_and_a_zero_duration_is_zero_seconds() {
        assert_eq!(shown(|out| write_duration(out, [0; 10])), "PT0S");
        assert_eq!(
            shown(|out| write_duration(out, [0, 0, 0, 0, 2, 30, 0, 0, 0, 0])),
            "PT2H30M"
        );
        assert_eq!(
            shown(|out| write_duration(out, [-1, 0, 0, -10, 0, 0, 0, 0, 0, 0])),
            "-P1Y10D"
        );
    }

    #[test]
    fn years_outside_four_digits_carry_a_sign_and_six_digits() {
        assert_eq!(
            shown(|out| write_date(out, 275_760, 9, 13)),
            "+275760-09-13"
        );
        assert_eq!(shown(|out| write_year_month(out, 12, 3)), "0012-03");
    }
}
