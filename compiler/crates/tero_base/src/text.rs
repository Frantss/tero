use crate::{TimeValue, Value, decimal};

#[cfg(test)]
mod tests;
mod time;

pub use tero_num::text::{
    FLOAT_TEXT_CAPACITY, Fixed, INT_TEXT_CAPACITY, ShortestDigits, UndecidedFloatText, bool_text,
    float_literal_text, float_text, int_text, shortest_digits,
};
pub use time::{
    write_date, write_date_time, write_duration, write_instant, write_month_day, write_time,
    write_time_value, write_year_month, write_zoned_date_time,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextError {
    NotPrintable,
    Float(UndecidedFloatText),
}

pub fn interpolation_text(value: &Value) -> Result<String, TextError> {
    Ok(match value {
        Value::Bool(value) => bool_text(*value).to_string(),
        Value::Int(value) => int_text(*value).as_str().to_string(),
        Value::Float(value) => float_text(*value)
            .map_err(TextError::Float)?
            .as_str()
            .to_string(),
        Value::Decimal(value) => decimal::text(*value).as_str().to_string(),
        Value::String(text) => text.clone(),
        Value::Time(time) => time_value_text(time),
        _ => return Err(TextError::NotPrintable),
    })
}

pub fn time_value_text(value: &TimeValue) -> String {
    let mut out = String::new();
    let _ = write_time_value(&mut out, value);
    out
}
