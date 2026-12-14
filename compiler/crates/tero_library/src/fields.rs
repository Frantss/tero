use crate::IntrinsicType;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Int,
    Bool,
    String,
    TimeZone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeField {
    pub name: &'static str,
    pub kind: FieldKind,
}

const fn field(name: &'static str, kind: FieldKind) -> TimeField {
    TimeField { name, kind }
}

const DURATION: &[TimeField] = &[
    field("years", FieldKind::Int),
    field("months", FieldKind::Int),
    field("weeks", FieldKind::Int),
    field("days", FieldKind::Int),
    field("hours", FieldKind::Int),
    field("minutes", FieldKind::Int),
    field("seconds", FieldKind::Int),
    field("milliseconds", FieldKind::Int),
    field("microseconds", FieldKind::Int),
    field("nanoseconds", FieldKind::Int),
    field("sign", FieldKind::Int),
    field("blank", FieldKind::Bool),
];

const DATE: &[TimeField] = &[
    field("year", FieldKind::Int),
    field("month", FieldKind::Int),
    field("day", FieldKind::Int),
    field("day_of_week", FieldKind::Int),
    field("day_of_year", FieldKind::Int),
    field("week_of_year", FieldKind::Int),
    field("year_of_week", FieldKind::Int),
    field("days_in_week", FieldKind::Int),
    field("days_in_month", FieldKind::Int),
    field("days_in_year", FieldKind::Int),
    field("months_in_year", FieldKind::Int),
    field("in_leap_year", FieldKind::Bool),
    field("month_code", FieldKind::String),
];

const TIME: &[TimeField] = &[
    field("hour", FieldKind::Int),
    field("minute", FieldKind::Int),
    field("second", FieldKind::Int),
    field("millisecond", FieldKind::Int),
    field("microsecond", FieldKind::Int),
    field("nanosecond", FieldKind::Int),
];

const DATETIME: &[TimeField] = &[
    field("year", FieldKind::Int),
    field("month", FieldKind::Int),
    field("day", FieldKind::Int),
    field("day_of_week", FieldKind::Int),
    field("day_of_year", FieldKind::Int),
    field("week_of_year", FieldKind::Int),
    field("year_of_week", FieldKind::Int),
    field("days_in_week", FieldKind::Int),
    field("days_in_month", FieldKind::Int),
    field("days_in_year", FieldKind::Int),
    field("months_in_year", FieldKind::Int),
    field("in_leap_year", FieldKind::Bool),
    field("month_code", FieldKind::String),
    field("hour", FieldKind::Int),
    field("minute", FieldKind::Int),
    field("second", FieldKind::Int),
    field("millisecond", FieldKind::Int),
    field("microsecond", FieldKind::Int),
    field("nanosecond", FieldKind::Int),
];

const ZONEDDATETIME: &[TimeField] = &[
    field("year", FieldKind::Int),
    field("month", FieldKind::Int),
    field("day", FieldKind::Int),
    field("day_of_week", FieldKind::Int),
    field("day_of_year", FieldKind::Int),
    field("week_of_year", FieldKind::Int),
    field("year_of_week", FieldKind::Int),
    field("days_in_week", FieldKind::Int),
    field("days_in_month", FieldKind::Int),
    field("days_in_year", FieldKind::Int),
    field("months_in_year", FieldKind::Int),
    field("in_leap_year", FieldKind::Bool),
    field("month_code", FieldKind::String),
    field("hour", FieldKind::Int),
    field("minute", FieldKind::Int),
    field("second", FieldKind::Int),
    field("millisecond", FieldKind::Int),
    field("microsecond", FieldKind::Int),
    field("nanosecond", FieldKind::Int),
    field("time_zone", FieldKind::TimeZone),
    field("offset", FieldKind::String),
    field("offset_nanoseconds", FieldKind::Int),
    field("hours_in_day", FieldKind::Int),
    field("epoch_milliseconds", FieldKind::Int),
];

const INSTANT: &[TimeField] = &[field("epoch_milliseconds", FieldKind::Int)];

const YEARMONTH: &[TimeField] = &[
    field("year", FieldKind::Int),
    field("month", FieldKind::Int),
    field("days_in_month", FieldKind::Int),
    field("in_leap_year", FieldKind::Bool),
];

const MONTHDAY: &[TimeField] = &[
    field("month_code", FieldKind::String),
    field("day", FieldKind::Int),
];

const TIMEZONE: &[TimeField] = &[field("id", FieldKind::String)];

pub fn time_fields(ty: IntrinsicType) -> &'static [TimeField] {
    match ty {
        IntrinsicType::Duration => DURATION,
        IntrinsicType::Date => DATE,
        IntrinsicType::Time => TIME,
        IntrinsicType::DateTime => DATETIME,
        IntrinsicType::ZonedDateTime => ZONEDDATETIME,
        IntrinsicType::Instant => INSTANT,
        IntrinsicType::YearMonth => YEARMONTH,
        IntrinsicType::MonthDay => MONTHDAY,
        IntrinsicType::TimeZone => TIMEZONE,
        _ => &[],
    }
}
