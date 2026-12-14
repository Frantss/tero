use std::cmp::Ordering;

use tero_base::calendar::{
    NANOSECONDS_PER_DAY, civil_from_days, day_of_week, day_of_year, days_from_civil, days_in_month,
    days_in_year, is_leap_year, iso_week,
};
use tero_base::{CalendarDate, DurationValue, TimeOfDay, TimeValue, Value};
use tero_library::{IntrinsicFunction as Fun, IntrinsicType, time_fields};

use super::failure::{Failure, Outcome};
use super::library::ordering;
use super::machine::Shapes;
use super::zones;

const NANOSECONDS_PER_SECOND: i128 = 1_000_000_000;
const NANOSECONDS_PER_MINUTE: i128 = 60 * NANOSECONDS_PER_SECOND;
const NANOSECONDS_PER_HOUR: i128 = 60 * NANOSECONDS_PER_MINUTE;
const MAX_DURATION_NANOSECONDS: i128 = (1 << 53) * NANOSECONDS_PER_SECOND;
const MAX_CALENDAR_UNIT: i64 = 1 << 32;
const MAX_EPOCH_NANOSECONDS: i128 = 100_000_000 * NANOSECONDS_PER_DAY;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Nanosecond,
    Microsecond,
    Millisecond,
    Second,
    Minute,
    Hour,
    Day,
}

fn out_of_range(what: &str) -> Failure {
    Failure::compile_time(format!(
        "{what} is outside the range of its type ([prelude.time.defect])"
    ))
}

fn zone_rules() -> Failure {
    Failure::unsupported_for(
        tero_rules::prelude::time_zone::RULES,
        "a time operation that needs zone rules, which are not available at compile time",
    )
}

fn reading_text() -> Failure {
    Failure::unsupported_for(
        tero_rules::prelude::time::FROM,
        "reading time text in a constant",
    )
}

fn time_ns(duration: &DurationValue) -> i128 {
    i128::from(duration.days) * NANOSECONDS_PER_DAY
        + i128::from(duration.hours) * NANOSECONDS_PER_HOUR
        + i128::from(duration.minutes) * NANOSECONDS_PER_MINUTE
        + i128::from(duration.seconds) * NANOSECONDS_PER_SECOND
        + i128::from(duration.milliseconds) * 1_000_000
        + i128::from(duration.microseconds) * 1_000
        + i128::from(duration.nanoseconds)
}

fn exact_ns(duration: &DurationValue) -> i128 {
    time_ns(duration) - i128::from(duration.days) * NANOSECONDS_PER_DAY
}

fn has_calendar_units(duration: &DurationValue) -> bool {
    duration.years != 0 || duration.months != 0 || duration.weeks != 0
}

fn largest_unit(duration: &DurationValue) -> Unit {
    [
        (duration.days, Unit::Day),
        (duration.hours, Unit::Hour),
        (duration.minutes, Unit::Minute),
        (duration.seconds, Unit::Second),
        (duration.milliseconds, Unit::Millisecond),
        (duration.microseconds, Unit::Microsecond),
    ]
    .into_iter()
    .find(|(count, _)| *count != 0)
    .map_or(Unit::Nanosecond, |(_, unit)| unit)
}

fn balance(total: i128, largest: Unit) -> Outcome<DurationValue> {
    let sign: i128 = if total < 0 { -1 } else { 1 };
    let mut rest = total.abs();
    let mut take = |unit_ns: i128, enabled: bool| -> Outcome<i64> {
        if !enabled {
            return Ok(0);
        }
        let count = rest / unit_ns;
        rest %= unit_ns;
        field_count(count * sign)
    };
    let days = take(NANOSECONDS_PER_DAY, largest >= Unit::Day)?;
    let hours = take(NANOSECONDS_PER_HOUR, largest >= Unit::Hour)?;
    let minutes = take(NANOSECONDS_PER_MINUTE, largest >= Unit::Minute)?;
    let seconds = take(NANOSECONDS_PER_SECOND, largest >= Unit::Second)?;
    let milliseconds = take(1_000_000, largest >= Unit::Millisecond)?;
    let microseconds = take(1_000, largest >= Unit::Microsecond)?;
    let nanoseconds = field_count(rest * sign)?;
    check_duration(DurationValue {
        days,
        hours,
        minutes,
        seconds,
        milliseconds,
        microseconds,
        nanoseconds,
        ..DurationValue::default()
    })
}

fn field_count(count: i128) -> Outcome<i64> {
    i64::try_from(count).map_err(|_| {
        Failure::compile_time(
            "a field of the duration doesn't fit an Int ([prelude.duration.fields], [prelude.time.defect])",
        )
    })
}

fn check_duration(duration: DurationValue) -> Outcome<DurationValue> {
    let within = [duration.years, duration.months, duration.weeks]
        .iter()
        .all(|count| count.unsigned_abs() < MAX_CALENDAR_UNIT as u64)
        && time_ns(&duration).abs() < MAX_DURATION_NANOSECONDS;
    if within {
        Ok(duration)
    } else {
        Err(Failure::compile_time(
            "the duration is outside the limits of Duration ([prelude.time.range])",
        ))
    }
}

fn negate_count(count: i64) -> Outcome<i64> {
    count.checked_neg().ok_or_else(|| {
        Failure::compile_time(
            "a field of the duration doesn't fit an Int when negated ([prelude.duration.fields], [prelude.time.defect])",
        )
    })
}

fn negated(duration: &DurationValue) -> Outcome<DurationValue> {
    Ok(DurationValue {
        years: negate_count(duration.years)?,
        months: negate_count(duration.months)?,
        weeks: negate_count(duration.weeks)?,
        days: negate_count(duration.days)?,
        hours: negate_count(duration.hours)?,
        minutes: negate_count(duration.minutes)?,
        seconds: negate_count(duration.seconds)?,
        milliseconds: negate_count(duration.milliseconds)?,
        microseconds: negate_count(duration.microseconds)?,
        nanoseconds: negate_count(duration.nanoseconds)?,
    })
}

fn signed(subtract: bool, duration: DurationValue) -> Outcome<DurationValue> {
    if subtract {
        negated(&duration)
    } else {
        Ok(duration)
    }
}

fn duration_add(left: &DurationValue, right: &DurationValue) -> Outcome<DurationValue> {
    if has_calendar_units(left) || has_calendar_units(right) {
        return Err(Failure::compile_time(
            "a duration with years, months or weeks can't be added ([prelude.duration.add])",
        ));
    }
    balance(
        time_ns(left) + time_ns(right),
        largest_unit(left).max(largest_unit(right)),
    )
}

fn duration_order(left: &DurationValue, right: &DurationValue) -> Outcome<Ordering> {
    if left == right {
        return Ok(Ordering::Equal);
    }
    if has_calendar_units(left) || has_calendar_units(right) {
        return Err(Failure::compile_time(
            "ordering a duration with years, months or weeks ([expressions.comparison.duration_order])",
        ));
    }
    Ok(time_ns(left).cmp(&time_ns(right)))
}

pub(super) fn order(left: &TimeValue, right: &TimeValue) -> Outcome<Ordering> {
    Ok(match (left, right) {
        (
            TimeValue::Instant {
                epoch_nanoseconds: left,
            },
            TimeValue::Instant {
                epoch_nanoseconds: right,
            },
        )
        | (
            TimeValue::ZonedDateTime {
                epoch_nanoseconds: left,
                ..
            },
            TimeValue::ZonedDateTime {
                epoch_nanoseconds: right,
                ..
            },
        ) => left.cmp(right),
        (
            TimeValue::DateTime(left_date, left_time),
            TimeValue::DateTime(right_date, right_time),
        ) => (date_key(left_date), time_key(left_time))
            .cmp(&(date_key(right_date), time_key(right_time))),
        (TimeValue::Date(left), TimeValue::Date(right)) => date_key(left).cmp(&date_key(right)),
        (TimeValue::Time(left), TimeValue::Time(right)) => time_key(left).cmp(&time_key(right)),
        (
            TimeValue::YearMonth {
                year: left_year,
                month: left_month,
            },
            TimeValue::YearMonth {
                year: right_year,
                month: right_month,
            },
        ) => (left_year, left_month).cmp(&(right_year, right_month)),
        (TimeValue::Duration(left), TimeValue::Duration(right)) => duration_order(left, right)?,
        _ => return Err(Failure::reported()),
    })
}

fn date_key(date: &CalendarDate) -> (i32, u8, u8) {
    (date.year, date.month, date.day)
}

fn time_key(time: &TimeOfDay) -> (u8, u8, u8, u32) {
    (time.hour, time.minute, time.second, time.nanosecond)
}

fn date_days(date: &CalendarDate) -> i64 {
    days_from_civil(date.year, date.month, date.day)
}

fn date_from_days(days: i64) -> Outcome<CalendarDate> {
    let first = days_from_civil(-271_821, 4, 19);
    let last = days_from_civil(275_760, 9, 13);
    if !(first..=last).contains(&days) {
        return Err(out_of_range("the date"));
    }
    let (year, month, day) = civil_from_days(days);
    Ok(CalendarDate { year, month, day })
}

fn time_ns_of_day(time: &TimeOfDay) -> i128 {
    i128::from(time.hour) * NANOSECONDS_PER_HOUR
        + i128::from(time.minute) * NANOSECONDS_PER_MINUTE
        + i128::from(time.second) * NANOSECONDS_PER_SECOND
        + i128::from(time.nanosecond)
}

fn time_from_ns(nanoseconds: i128) -> TimeOfDay {
    let seconds = nanoseconds / NANOSECONDS_PER_SECOND;
    TimeOfDay {
        hour: (seconds / 3600) as u8,
        minute: (seconds / 60 % 60) as u8,
        second: (seconds % 60) as u8,
        nanosecond: (nanoseconds % NANOSECONDS_PER_SECOND) as u32,
    }
}

fn add_calendar(date: &CalendarDate, duration: &DurationValue) -> Outcome<CalendarDate> {
    let month_index = i64::from(date.year) * 12
        + i64::from(date.month - 1)
        + duration.years * 12
        + duration.months;
    let year = i32::try_from(month_index.div_euclid(12)).map_err(|_| out_of_range("the date"))?;
    let month = (month_index.rem_euclid(12) + 1) as u8;
    let day = date.day.min(days_in_month(year, month).unwrap_or(date.day));
    let constrained = CalendarDate { year, month, day };
    let shift = i128::from(duration.weeks) * 7 + i128::from(duration.days);
    let days = i128::from(date_days(&constrained)) + shift;
    date_from_days(i64::try_from(days).map_err(|_| out_of_range("the date"))?)
}

fn add_to_date(date: &CalendarDate, duration: &DurationValue) -> Outcome<CalendarDate> {
    let whole_days = exact_ns(duration) / NANOSECONDS_PER_DAY;
    let calendar = DurationValue {
        years: duration.years,
        months: duration.months,
        weeks: duration.weeks,
        days: i64::try_from(whole_days)
            .ok()
            .and_then(|whole| duration.days.checked_add(whole))
            .ok_or_else(|| out_of_range("the date"))?,
        ..DurationValue::default()
    };
    add_calendar(date, &calendar)
}

fn add_to_date_time(
    date: &CalendarDate,
    time: &TimeOfDay,
    duration: &DurationValue,
) -> Outcome<(CalendarDate, TimeOfDay)> {
    let calendar = DurationValue {
        years: duration.years,
        months: duration.months,
        weeks: duration.weeks,
        days: duration.days,
        ..DurationValue::default()
    };
    let moved = add_calendar(date, &calendar)?;
    let total = time_ns_of_day(time) + exact_ns(duration);
    let carry = total.div_euclid(NANOSECONDS_PER_DAY);
    let within_day = total.rem_euclid(NANOSECONDS_PER_DAY);
    let shifted = add_calendar(
        &moved,
        &DurationValue {
            days: i64::try_from(carry).map_err(|_| out_of_range("the date and time"))?,
            ..DurationValue::default()
        },
    )?;
    Ok((shifted, time_from_ns(within_day)))
}

fn add_to_time(time: &TimeOfDay, duration: &DurationValue) -> TimeOfDay {
    let total = time_ns_of_day(time) + exact_ns(duration);
    time_from_ns(total.rem_euclid(NANOSECONDS_PER_DAY))
}

fn date_time_ns(date: &CalendarDate, time: &TimeOfDay) -> i128 {
    i128::from(date_days(date)) * NANOSECONDS_PER_DAY + time_ns_of_day(time)
}

fn instant_add(epoch: i128, duration: &DurationValue) -> Outcome<TimeValue> {
    if has_calendar_units(duration) || duration.days != 0 {
        return Err(Failure::compile_time(
            "an instant can't take a duration with years, months, weeks or days ([prelude.instant.add])",
        ));
    }
    let total = epoch + exact_ns(duration);
    if total.abs() > MAX_EPOCH_NANOSECONDS {
        return Err(out_of_range("the instant"));
    }
    Ok(TimeValue::Instant {
        epoch_nanoseconds: total,
    })
}

fn duration_value(duration: DurationValue) -> Value {
    Value::Time(TimeValue::Duration(duration))
}

fn single_unit(count: i64, set: fn(&mut DurationValue, i64)) -> Outcome<Value> {
    let mut duration = DurationValue::default();
    set(&mut duration, count);
    check_duration(duration).map(duration_value)
}

fn exact_between(from: i128, to: i128, largest: Unit) -> Outcome<Value> {
    balance(to - from, largest).map(duration_value)
}

pub(super) fn call(shapes: Shapes, function: Fun, args: &[Value]) -> Option<Outcome<Value>> {
    let time = |value: &Value| match value {
        Value::Time(time) => Some(time.clone()),
        _ => None,
    };
    let result = match (function, args) {
        (Fun::TimeZoneFrom, [Value::String(name)]) => zones::canonical(name)
            .map(|zone| Value::Time(TimeValue::TimeZone(zone)))
            .ok_or_else(|| {
                Failure::compile_time(format!(
                    "`TimeZone.from` fails with TemporalFailure.UnknownTimeZone: no zone is named `{name}`"
                ))
            }),
        (
            Fun::InstantFrom
            | Fun::ZonedDateTimeFrom
            | Fun::DateTimeFrom
            | Fun::DateFrom
            | Fun::TimeFrom
            | Fun::DurationFrom
            | Fun::YearMonthFrom
            | Fun::MonthDayFrom,
            _,
        ) => Err(reading_text()),
        (Fun::DurationYears, [Value::Int(count)]) => single_unit(*count, |d, n| d.years = n),
        (Fun::DurationMonths, [Value::Int(count)]) => single_unit(*count, |d, n| d.months = n),
        (Fun::DurationWeeks, [Value::Int(count)]) => single_unit(*count, |d, n| d.weeks = n),
        (Fun::DurationDays, [Value::Int(count)]) => single_unit(*count, |d, n| d.days = n),
        (Fun::DurationHours, [Value::Int(count)]) => single_unit(*count, |d, n| d.hours = n),
        (Fun::DurationMinutes, [Value::Int(count)]) => single_unit(*count, |d, n| d.minutes = n),
        (Fun::DurationSeconds, [Value::Int(count)]) => single_unit(*count, |d, n| d.seconds = n),
        (Fun::DurationMilliseconds, [Value::Int(count)]) => {
            single_unit(*count, |d, n| d.milliseconds = n)
        }
        (Fun::DurationMicroseconds, [Value::Int(count)]) => {
            single_unit(*count, |d, n| d.microseconds = n)
        }
        (Fun::DurationNanoseconds, [Value::Int(count)]) => {
            single_unit(*count, |d, n| d.nanoseconds = n)
        }
        (Fun::DurationAdd, [first, second]) => match (time(first), time(second)) {
            (Some(TimeValue::Duration(left)), Some(TimeValue::Duration(right))) => {
                duration_add(&left, &right).map(duration_value)
            }
            _ => Err(Failure::reported()),
        },
        (Fun::DurationSubtract, [first, second]) => match (time(first), time(second)) {
            (Some(TimeValue::Duration(left)), Some(TimeValue::Duration(right))) => {
                negated(&right)
                    .and_then(|right| duration_add(&left, &right))
                    .map(duration_value)
            }
            _ => Err(Failure::reported()),
        },
        (Fun::DurationNegated, [first]) => match time(first) {
            Some(TimeValue::Duration(duration)) => negated(&duration).map(duration_value),
            _ => Err(Failure::reported()),
        },
        (Fun::DurationAbs, [first]) => match time(first) {
            Some(TimeValue::Duration(duration)) => {
                let negative = [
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
                ]
                .iter()
                .any(|count| *count < 0);
                signed(negative, duration).map(duration_value)
            }
            _ => Err(Failure::reported()),
        },
        (Fun::DurationCompare, [first, second]) => match (time(first), time(second)) {
            (Some(TimeValue::Duration(left)), Some(TimeValue::Duration(right))) => {
                duration_order(&left, &right).map(|found| ordering(shapes, found))
            }
            _ => Err(Failure::reported()),
        },
        (Fun::DateAdd | Fun::DateSubtract, [first, second]) => match (time(first), time(second)) {
            (Some(TimeValue::Date(date)), Some(TimeValue::Duration(duration))) => {
                signed(function == Fun::DateSubtract, duration)
                    .and_then(|duration| add_to_date(&date, &duration))
                    .map(|date| Value::Time(TimeValue::Date(date)))
            }
            _ => Err(Failure::reported()),
        },
        (Fun::DateUntil | Fun::DateSince, [first, second]) => match (time(first), time(second)) {
            (Some(TimeValue::Date(date)), Some(TimeValue::Date(other))) => {
                let difference = date_days(&other) - date_days(&date);
                let days = if function == Fun::DateUntil {
                    difference
                } else {
                    -difference
                };
                Ok(duration_value(DurationValue {
                    days,
                    ..DurationValue::default()
                }))
            }
            _ => Err(Failure::reported()),
        },
        (Fun::DateToDateTime, [first, second]) => match (time(first), time(second)) {
            (Some(TimeValue::Date(date)), Some(TimeValue::Time(time))) => {
                Ok(Value::Time(TimeValue::DateTime(date, time)))
            }
            _ => Err(Failure::reported()),
        },
        (Fun::DateToYearMonth, [first]) => match time(first) {
            Some(TimeValue::Date(date)) => Ok(Value::Time(TimeValue::YearMonth {
                year: date.year,
                month: date.month,
            })),
            _ => Err(Failure::reported()),
        },
        (Fun::DateToMonthDay, [first]) => match time(first) {
            Some(TimeValue::Date(date)) => Ok(Value::Time(TimeValue::MonthDay {
                month: date.month,
                day: date.day,
            })),
            _ => Err(Failure::reported()),
        },
        (Fun::TimeAdd | Fun::TimeSubtract, [first, second]) => match (time(first), time(second)) {
            (Some(TimeValue::Time(time)), Some(TimeValue::Duration(duration))) => {
                signed(function == Fun::TimeSubtract, duration)
                    .map(|duration| Value::Time(TimeValue::Time(add_to_time(&time, &duration))))
            }
            _ => Err(Failure::reported()),
        },
        (Fun::TimeUntil | Fun::TimeSince, [first, second]) => match (time(first), time(second)) {
            (Some(TimeValue::Time(time)), Some(TimeValue::Time(other))) => {
                let (from, to) = if function == Fun::TimeUntil {
                    (time_ns_of_day(&time), time_ns_of_day(&other))
                } else {
                    (time_ns_of_day(&other), time_ns_of_day(&time))
                };
                exact_between(from, to, Unit::Hour)
            }
            _ => Err(Failure::reported()),
        },
        (Fun::DateTimeAdd | Fun::DateTimeSubtract, [first, second]) => {
            match (time(first), time(second)) {
                (Some(TimeValue::DateTime(date, time)), Some(TimeValue::Duration(duration))) => {
                    signed(function == Fun::DateTimeSubtract, duration)
                        .and_then(|duration| add_to_date_time(&date, &time, &duration))
                        .map(|(date, time)| Value::Time(TimeValue::DateTime(date, time)))
                }
                _ => Err(Failure::reported()),
            }
        }
        (Fun::DateTimeUntil | Fun::DateTimeSince, [first, second]) => {
            match (time(first), time(second)) {
                (
                    Some(TimeValue::DateTime(date, time)),
                    Some(TimeValue::DateTime(other_date, other_time)),
                ) => {
                    let (from, to) = if function == Fun::DateTimeUntil {
                        (date_time_ns(&date, &time), date_time_ns(&other_date, &other_time))
                    } else {
                        (date_time_ns(&other_date, &other_time), date_time_ns(&date, &time))
                    };
                    exact_between(from, to, Unit::Day)
                }
                _ => Err(Failure::reported()),
            }
        }
        (Fun::DateTimeToDate, [first]) => match time(first) {
            Some(TimeValue::DateTime(date, _)) => Ok(Value::Time(TimeValue::Date(date))),
            _ => Err(Failure::reported()),
        },
        (Fun::DateTimeToTime, [first]) => match time(first) {
            Some(TimeValue::DateTime(_, time)) => Ok(Value::Time(TimeValue::Time(time))),
            _ => Err(Failure::reported()),
        },
        (Fun::InstantAdd | Fun::InstantSubtract, [first, second]) => {
            match (time(first), time(second)) {
                (
                    Some(TimeValue::Instant { epoch_nanoseconds }),
                    Some(TimeValue::Duration(duration)),
                ) => {
                    signed(function == Fun::InstantSubtract, duration)
                        .and_then(|duration| instant_add(epoch_nanoseconds, &duration))
                        .map(Value::Time)
                }
                _ => Err(Failure::reported()),
            }
        }
        (Fun::InstantUntil | Fun::InstantSince, [first, second]) => {
            match (time(first), time(second)) {
                (
                    Some(TimeValue::Instant {
                        epoch_nanoseconds: epoch,
                    }),
                    Some(TimeValue::Instant {
                        epoch_nanoseconds: other,
                    }),
                ) => {
                    let (from, to) = if function == Fun::InstantUntil {
                        (epoch, other)
                    } else {
                        (other, epoch)
                    };
                    exact_between(from, to, Unit::Second)
                }
                _ => Err(Failure::reported()),
            }
        }
        (Fun::InstantFromEpochMilliseconds, [Value::Int(milliseconds)]) => {
            let epoch = i128::from(*milliseconds) * 1_000_000;
            if epoch.abs() > MAX_EPOCH_NANOSECONDS {
                Err(out_of_range("the instant"))
            } else {
                Ok(Value::Time(TimeValue::Instant {
                    epoch_nanoseconds: epoch,
                }))
            }
        }
        (Fun::YearMonthToDate, [first, Value::Int(day)]) => match time(first) {
            Some(TimeValue::YearMonth { year, month }) => {
                let last = i64::from(days_in_month(year, month).unwrap_or(28));
                if *day < 1 {
                    Err(out_of_range("the day"))
                } else {
                    Ok(Value::Time(TimeValue::Date(CalendarDate {
                        year,
                        month,
                        day: (*day).min(last) as u8,
                    })))
                }
            }
            _ => Err(Failure::reported()),
        },
        (Fun::MonthDayToDate, [first, Value::Int(year)]) => match time(first) {
            Some(TimeValue::MonthDay { month, day }) => i32::try_from(*year)
                .ok()
                .and_then(|year| {
                    let last = days_in_month(year, month)?;
                    Some(Value::Time(TimeValue::Date(CalendarDate {
                        year,
                        month,
                        day: day.min(last),
                    })))
                })
                .ok_or_else(|| out_of_range("the year")),
            _ => Err(Failure::reported()),
        },
        (
            Fun::DateToZonedDateTime
            | Fun::DateTimeToZonedDateTime
            | Fun::InstantToZonedDateTime
            | Fun::ZonedDateTimeAdd
            | Fun::ZonedDateTimeSubtract
            | Fun::ZonedDateTimeUntil
            | Fun::ZonedDateTimeSince
            | Fun::ZonedDateTimeToInstant
            | Fun::ZonedDateTimeToDate
            | Fun::ZonedDateTimeToDateTime
            | Fun::ZonedDateTimeToTime
            | Fun::ZonedDateTimeWithTimeZone
            | Fun::ZonedDateTimeStartOfDay,
            _,
        ) => Err(zone_rules()),
        (
            Fun::YearMonthAdd | Fun::YearMonthSubtract | Fun::YearMonthUntil | Fun::YearMonthSince,
            _,
        ) => Err(Failure::unsupported("year-month arithmetic in a constant")),
        _ => return None,
    };
    Some(result)
}

pub(super) fn field(value: &TimeValue, kind: IntrinsicType, index: usize) -> Outcome<Value> {
    let name = time_fields(kind)
        .get(index)
        .map(|field| field.name)
        .ok_or_else(Failure::reported)?;
    let date_field = |date: &CalendarDate| -> Option<Value> {
        let days = date_days(date);
        Some(match name {
            "year" => Value::Int(i64::from(date.year)),
            "month" => Value::Int(i64::from(date.month)),
            "day" => Value::Int(i64::from(date.day)),
            "day_of_week" => Value::Int(i64::from(day_of_week(days))),
            "day_of_year" => Value::Int(i64::from(day_of_year(date.year, date.month, date.day))),
            "week_of_year" => Value::Int(i64::from(iso_week(date.year, date.month, date.day).1)),
            "year_of_week" => Value::Int(i64::from(iso_week(date.year, date.month, date.day).0)),
            "days_in_week" => Value::Int(7),
            "days_in_month" => Value::Int(i64::from(days_in_month(date.year, date.month)?)),
            "days_in_year" => Value::Int(i64::from(days_in_year(date.year))),
            "months_in_year" => Value::Int(12),
            "in_leap_year" => Value::Bool(is_leap_year(date.year)),
            "month_code" => Value::String(format!("M{:02}", date.month)),
            _ => return None,
        })
    };
    let clock_field = |clock: &TimeOfDay| -> Option<Value> {
        Some(match name {
            "hour" => Value::Int(i64::from(clock.hour)),
            "minute" => Value::Int(i64::from(clock.minute)),
            "second" => Value::Int(i64::from(clock.second)),
            "millisecond" => Value::Int(i64::from(clock.nanosecond / 1_000_000)),
            "microsecond" => Value::Int(i64::from(clock.nanosecond / 1_000 % 1_000)),
            "nanosecond" => Value::Int(i64::from(clock.nanosecond % 1_000)),
            _ => return None,
        })
    };
    let found = match value {
        TimeValue::Date(date) => date_field(date),
        TimeValue::Time(clock) => clock_field(clock),
        TimeValue::DateTime(date, clock) => date_field(date).or_else(|| clock_field(clock)),
        TimeValue::Instant { epoch_nanoseconds } => {
            Some(Value::Int(epoch_nanoseconds.div_euclid(1_000_000) as i64))
        }
        TimeValue::YearMonth { year, month } => match name {
            "year" => Some(Value::Int(i64::from(*year))),
            "month" => Some(Value::Int(i64::from(*month))),
            "days_in_month" => days_in_month(*year, *month).map(|days| Value::Int(i64::from(days))),
            "in_leap_year" => Some(Value::Bool(is_leap_year(*year))),
            _ => None,
        },
        TimeValue::MonthDay { month, day } => match name {
            "month_code" => Some(Value::String(format!("M{month:02}"))),
            "day" => Some(Value::Int(i64::from(*day))),
            _ => None,
        },
        TimeValue::TimeZone(zone) => Some(Value::String(zone.clone())),
        TimeValue::Duration(duration) => {
            let counts = [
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
            match name {
                "years" => Some(Value::Int(duration.years)),
                "months" => Some(Value::Int(duration.months)),
                "weeks" => Some(Value::Int(duration.weeks)),
                "days" => Some(Value::Int(duration.days)),
                "hours" => Some(Value::Int(duration.hours)),
                "minutes" => Some(Value::Int(duration.minutes)),
                "seconds" => Some(Value::Int(duration.seconds)),
                "milliseconds" => Some(Value::Int(duration.milliseconds)),
                "microseconds" => Some(Value::Int(duration.microseconds)),
                "nanoseconds" => Some(Value::Int(duration.nanoseconds)),
                "sign" => Some(Value::Int(match counts.iter().find(|count| **count != 0) {
                    Some(count) => count.signum(),
                    None => 0,
                })),
                "blank" => Some(Value::Bool(counts.iter().all(|count| *count == 0))),
                _ => None,
            }
        }
        TimeValue::ZonedDateTime { .. } => return Err(zone_rules()),
    };
    found.ok_or_else(Failure::reported)
}
