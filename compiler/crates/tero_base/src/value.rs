#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Decimal {
    pub negative: bool,
    pub coefficient: u128,
    pub scale: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TimeOfDay {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub nanosecond: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DurationValue {
    pub years: i64,
    pub months: i64,
    pub weeks: i64,
    pub days: i64,
    pub hours: i64,
    pub minutes: i64,
    pub seconds: i64,
    pub milliseconds: i64,
    pub microseconds: i64,
    pub nanoseconds: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TimeValue {
    Instant {
        epoch_nanoseconds: i128,
    },
    ZonedDateTime {
        epoch_nanoseconds: i128,
        offset_seconds: i32,
        zone: String,
    },
    DateTime(CalendarDate, TimeOfDay),
    Date(CalendarDate),
    Time(TimeOfDay),
    YearMonth {
        year: i32,
        month: u8,
    },
    MonthDay {
        month: u8,
        day: u8,
    },
    Duration(DurationValue),
    TimeZone(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathSegment {
    pub text: String,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StringPart {
    Text(String),
    Interpolation {
        path: Vec<PathSegment>,
        start: u32,
        end: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringLiteral {
    pub parts: Vec<StringPart>,
    pub multi_line: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Decimal(Decimal),
    String(String),
    Unit,
    Time(TimeValue),
    Record(Vec<Value>),
    Variant { index: u32, fields: Vec<Value> },
    Array(Vec<Value>),
    Map(Vec<(Value, Value)>),
    Set(Vec<Value>),
}
