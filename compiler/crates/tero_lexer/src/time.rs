use tero_base::calendar::days_in_month;
use tero_base::{CalendarDate, TimeOfDay, TimeValue};
use tero_rules::lexical;

use crate::scan::{Rejection, Scanned, skip_while, word_byte_at};
use crate::token::TokenKind;

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const MAX_FRACTION_DIGITS: usize = 9;

struct Failure {
    rejection: Rejection,
    end: usize,
}

struct RawClock {
    hour: u32,
    minute: u32,
    second: u32,
    nanosecond: u32,
}

struct Offset {
    negative: bool,
    hour: u32,
    minute: u32,
}

fn days_from_civil(date: &CalendarDate) -> i64 {
    let year = i64::from(date.year) - i64::from(date.month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = (i64::from(date.month) + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(date.day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn epoch_nanoseconds(date: &CalendarDate, time: &TimeOfDay, offset_minutes: i16) -> i128 {
    let seconds = i128::from(days_from_civil(date)) * 86_400
        + i128::from(time.hour) * 3_600
        + i128::from(time.minute) * 60
        + i128::from(time.second)
        - i128::from(offset_minutes) * 60;
    seconds * 1_000_000_000 + i128::from(time.nanosecond)
}

fn digits_at(bytes: &[u8], at: usize, count: usize) -> Option<u32> {
    let slice = bytes.get(at..at + count)?;
    slice.iter().all(u8::is_ascii_digit).then(|| {
        slice
            .iter()
            .fold(0, |value, digit| value * 10 + u32::from(digit - b'0'))
    })
}

fn extended_year_at(bytes: &[u8], at: usize) -> bool {
    matches!(bytes.get(at), Some(b'+' | b'-')) && digits_at(bytes, at + 1, 6).is_some()
}

fn literal_run_end(bytes: &[u8], from: usize) -> usize {
    let mut end = from;
    while let Some(byte) = bytes.get(end) {
        let continues = byte.is_ascii_alphanumeric()
            || *byte == b':'
            || (matches!(byte, b'.' | b'+' | b'-')
                && bytes.get(end + 1).is_some_and(u8::is_ascii_digit));
        if !continues {
            break;
        }
        end += 1;
    }
    end
}

struct Reader<'a> {
    text: &'a str,
    start: usize,
    run_end: usize,
}

impl Reader<'_> {
    fn bytes(&self) -> &[u8] {
        self.text.as_bytes()
    }

    fn only_forms(&self, message: &str) -> Failure {
        Failure {
            rejection: Rejection::broken(
                lexical::time::FORMS_ONLY,
                self.start,
                self.run_end,
                format!("`{}` {message}", &self.text[self.start..self.run_end]),
            ),
            end: self.run_end,
        }
    }

    fn clock(&self, at: usize) -> Result<(RawClock, usize), Failure> {
        let bytes = self.bytes();
        let malformed = || {
            self.only_forms(
                "isn't a time literal form: a clock is `hh:mm`, `hh:mm:ss` or `hh:mm:ss.fraction`",
            )
        };
        let (Some(hour), Some(b':'), Some(minute)) = (
            digits_at(bytes, at, 2),
            bytes.get(at + 2).copied(),
            digits_at(bytes, at + 3, 2),
        ) else {
            return Err(malformed());
        };
        let mut cursor = at + 5;
        let mut second = 0;
        let mut nanosecond = 0;
        if bytes.get(cursor) == Some(&b':') && digits_at(bytes, cursor + 1, 2).is_some() {
            let Some(value) = digits_at(bytes, cursor + 1, 2) else {
                return Err(malformed());
            };
            second = value;
            cursor += 3;
            if bytes.get(cursor) == Some(&b'.') {
                let digits_end = skip_while(bytes, cursor + 1, |byte| byte.is_ascii_digit());
                let digit_count = digits_end - (cursor + 1);
                if digit_count == 0 {
                    return Err(malformed());
                }
                if digit_count > MAX_FRACTION_DIGITS {
                    return Err(Failure {
                        rejection: Rejection::broken(
                            lexical::time::FRACTION,
                            cursor,
                            digits_end,
                            format!(
                                "the fraction of a second has {digit_count} digits: a time literal allows 1 to {MAX_FRACTION_DIGITS}"
                            ),
                        ),
                        end: digits_end,
                    });
                }
                let digits = &self.text[cursor + 1..digits_end];
                nanosecond = format!("{digits:0<9}").parse().unwrap_or(0);
                cursor = digits_end;
            }
        }
        Ok((
            RawClock {
                hour,
                minute,
                second,
                nanosecond,
            },
            cursor,
        ))
    }

    fn offset(&self, at: usize) -> Result<Option<(Offset, usize)>, Failure> {
        let bytes = self.bytes();
        match bytes.get(at) {
            Some(b'Z') => Ok(Some((
                Offset {
                    negative: false,
                    hour: 0,
                    minute: 0,
                },
                at + 1,
            ))),
            Some(sign @ (b'+' | b'-')) if bytes.get(at + 1).is_some_and(u8::is_ascii_digit) => {
                match (
                    digits_at(bytes, at + 1, 2),
                    bytes.get(at + 3).copied(),
                    digits_at(bytes, at + 4, 2),
                ) {
                    (Some(hour), Some(b':'), Some(minute)) => Ok(Some((
                        Offset {
                            negative: *sign == b'-',
                            hour,
                            minute,
                        },
                        at + 6,
                    ))),
                    _ => Err(self.only_forms(
                        "isn't a time literal form: a UTC offset is `Z`, `+hh:mm` or `-hh:mm`",
                    )),
                }
            }
            _ => Ok(None),
        }
    }
}

fn checked_date(year: i32, month: u32, day: u32) -> Result<CalendarDate, String> {
    let Some(length) = u8::try_from(month)
        .ok()
        .and_then(|month| days_in_month(year, month))
    else {
        return Err(format!(
            "month {month:02} doesn't exist: months go from 01 to 12"
        ));
    };
    if day < 1 || day > u32::from(length) {
        return Err(format!(
            "{} {year:04} has no day {day:02}: it has {length} days",
            MONTH_NAMES[month as usize - 1]
        ));
    }
    let date = CalendarDate {
        year,
        month: month as u8,
        day: day as u8,
    };
    if (year, month, day) < EARLIEST_DATE || (year, month, day) > LATEST_DATE {
        return Err(format!(
            "{year:+07}-{month:02}-{day:02} is outside the dates of Temporal, {:+07}-{:02}-{:02} to {:+07}-{:02}-{:02}",
            EARLIEST_DATE.0,
            EARLIEST_DATE.1,
            EARLIEST_DATE.2,
            LATEST_DATE.0,
            LATEST_DATE.1,
            LATEST_DATE.2
        ));
    }
    Ok(date)
}

const EARLIEST_DATE: (i32, u32, u32) = (-271_821, 4, 19);
const LATEST_DATE: (i32, u32, u32) = (275_760, 9, 13);

fn checked_clock(clock: &RawClock) -> Result<TimeOfDay, String> {
    if clock.hour > 23 {
        return Err(format!(
            "hour {:02} doesn't exist: hours go from 00 to 23",
            clock.hour
        ));
    }
    if clock.minute > 59 {
        return Err(format!(
            "minute {:02} doesn't exist: minutes go from 00 to 59",
            clock.minute
        ));
    }
    if clock.second > 60 {
        return Err(format!(
            "second {:02} doesn't exist: seconds go from 00 to 60",
            clock.second
        ));
    }
    Ok(TimeOfDay {
        hour: clock.hour as u8,
        minute: clock.minute as u8,
        second: clock.second.min(59) as u8,
        nanosecond: clock.nanosecond,
    })
}

fn checked_offset(offset: &Offset) -> Result<i16, String> {
    if offset.hour > 23 || offset.minute > 59 {
        return Err(format!(
            "the UTC offset {:02}:{:02} doesn't exist: it goes up to 23:59",
            offset.hour, offset.minute
        ));
    }
    let minutes = (offset.hour * 60 + offset.minute) as i16;
    Ok(if offset.negative { -minutes } else { minutes })
}

fn parse_time(text: &str, start: usize) -> Result<(TimeValue, usize), Failure> {
    let bytes = text.as_bytes();
    let body = start + 1;
    let reader = Reader {
        text,
        start,
        run_end: literal_run_end(bytes, body),
    };
    let mut date = None;
    let mut clock = None;
    let mut offset = None;
    let mut cursor;
    let year_length = if extended_year_at(bytes, body) { 7 } else { 4 };
    let year = if year_length == 7 {
        let magnitude = digits_at(bytes, body + 1, 6).map(|digits| digits as i32);
        magnitude.map(|digits| if bytes[body] == b'-' { -digits } else { digits })
    } else {
        digits_at(bytes, body, 4).map(|digits| digits as i32)
    };
    if year.is_some() && bytes.get(body + year_length) == Some(&b'-') {
        let (Some(year), Some(month), Some(day), Some(b'-')) = (
            year,
            digits_at(bytes, body + year_length + 1, 2),
            digits_at(bytes, body + year_length + 4, 2),
            bytes.get(body + year_length + 3).copied(),
        ) else {
            return Err(reader.only_forms("isn't a time literal form: a date is `yyyy-mm-dd`"));
        };
        if year_length == 7 && (0..=9999).contains(&year) {
            return Err(reader.only_forms(
                "isn't a time literal form: a year from 0000 to 9999 is written with four digits and no sign",
            ));
        }
        date = Some((year, month, day));
        cursor = body + year_length + 6;
        match bytes.get(cursor) {
            Some(b'T') => {
                let (value, after_clock) = reader.clock(cursor + 1)?;
                clock = Some(value);
                cursor = after_clock;
                if let Some((value, after_offset)) = reader.offset(cursor)? {
                    offset = Some(value);
                    cursor = after_offset;
                }
            }
            Some(b' ')
                if digits_at(bytes, cursor + 1, 2).is_some()
                    && bytes.get(cursor + 3) == Some(&b':') =>
            {
                let end = literal_run_end(bytes, cursor + 1);
                let reader = Reader {
                    run_end: end,
                    ..reader
                };
                return Err(reader.only_forms("isn't a time literal form: a space doesn't separate the date and the clock, write `T`"));
            }
            _ => {}
        }
    } else if digits_at(bytes, body, 2).is_some() && bytes.get(body + 2) == Some(&b':') {
        let (value, after_clock) = reader.clock(body)?;
        clock = Some(value);
        cursor = after_clock;
    } else {
        return Err(reader.only_forms("isn't a time literal form"));
    }
    let signed_digit_follows = matches!(bytes.get(cursor), Some(b'+' | b'-'))
        && bytes.get(cursor + 1).is_some_and(u8::is_ascii_digit);
    if word_byte_at(text, cursor)
        || signed_digit_follows
        || (bytes.get(cursor) == Some(&b'.')
            && bytes.get(cursor + 1).is_some_and(u8::is_ascii_digit))
    {
        return Err(reader.only_forms("isn't a time literal form: extra characters follow it"));
    }
    if bytes.get(cursor) == Some(&b'[') {
        let end = match text[cursor..].find([']', '\n']) {
            Some(offset) if bytes[cursor + offset] == b']' => cursor + offset + 1,
            Some(offset) => cursor + offset,
            None => text.len(),
        };
        return Err(Failure {
            rejection: Rejection::broken(
                lexical::time::NO_ZONED,
                cursor,
                end,
                "a time literal can't have a time zone in brackets: ZonedDateTime has no literal",
            ),
            end,
        });
    }
    let unchecked = |message: String| Failure {
        rejection: Rejection::broken(
            lexical::time::CHECKED,
            start,
            cursor,
            format!(
                "`{}` names a time that doesn't exist: {message}",
                &text[start..cursor]
            ),
        ),
        end: cursor,
    };
    let date = match date {
        Some((year, month, day)) => Some(checked_date(year, month, day).map_err(unchecked)?),
        None => None,
    };
    let time = match &clock {
        Some(clock) => Some(checked_clock(clock).map_err(unchecked)?),
        None => None,
    };
    let value = match (date, time, offset) {
        (Some(date), Some(time), Some(offset)) => {
            let offset_minutes = checked_offset(&offset).map_err(unchecked)?;
            TimeValue::Instant {
                epoch_nanoseconds: epoch_nanoseconds(&date, &time, offset_minutes),
            }
        }
        (Some(date), Some(time), None) => TimeValue::DateTime(date, time),
        (Some(date), None, _) => TimeValue::Date(date),
        (None, Some(time), _) => TimeValue::Time(time),
        (None, None, _) => unreachable!("a time literal has a date or a clock"),
    };
    Ok((value, cursor))
}

pub(crate) fn scan_time(text: &str, start: usize) -> Scanned {
    let bytes = text.as_bytes();
    let body = start + 1;
    let signed_year = matches!(bytes.get(body), Some(b'+' | b'-'))
        && bytes.get(body + 1).is_some_and(u8::is_ascii_digit);
    if signed_year && !extended_year_at(bytes, body) {
        let end = literal_run_end(bytes, body + 1);
        return Scanned {
            end,
            outcome: Err(Rejection::broken(
                lexical::time::FORMS_ONLY,
                start,
                end,
                format!(
                    "`{}` isn't a time literal form: a year with a sign has six digits, and a year without one has four",
                    &text[start..end]
                ),
            )),
        };
    }
    if !signed_year && !bytes.get(body).is_some_and(u8::is_ascii_digit) {
        return Scanned {
            end: literal_run_end(bytes, body),
            outcome: Err(Rejection::broken(
                lexical::time::AT_DIGIT,
                start,
                body,
                "`@` starts a time literal, so a digit, or a sign and a digit, must follow it directly",
            )),
        };
    }
    match parse_time(text, start) {
        Ok((value, end)) => Scanned {
            end,
            outcome: Ok(TokenKind::Time(value)),
        },
        Err(failure) => Scanned {
            end: failure.end,
            outcome: Err(failure.rejection),
        },
    }
}
