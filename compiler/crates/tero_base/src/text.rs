use core::fmt::{self, Write};

use crate::{TimeValue, Value, decimal};

mod float;
#[cfg(test)]
mod tests;
mod time;

pub use float::{
    FLOAT_TEXT_CAPACITY, ShortestDigits, UndecidedFloatText, float_text, shortest_digits,
};
pub use time::{
    write_date, write_date_time, write_duration, write_instant, write_month_day, write_time,
    write_time_value, write_year_month, write_zoned_date_time,
};

pub const INT_TEXT_CAPACITY: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixed<const N: usize> {
    bytes: [u8; N],
    length: usize,
}

impl<const N: usize> Fixed<N> {
    pub fn new() -> Fixed<N> {
        Fixed {
            bytes: [0; N],
            length: 0,
        }
    }

    pub fn push(&mut self, byte: u8) {
        if self.length < N {
            self.bytes[self.length] = byte;
            self.length += 1;
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(self.as_bytes()).unwrap_or("")
    }
}

impl<const N: usize> Default for Fixed<N> {
    fn default() -> Fixed<N> {
        Fixed::new()
    }
}

impl<const N: usize> Write for Fixed<N> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.length + text.len() > N {
            return Err(fmt::Error);
        }
        self.bytes[self.length..self.length + text.len()].copy_from_slice(text.as_bytes());
        self.length += text.len();
        Ok(())
    }
}

pub fn int_text(value: i64) -> Fixed<INT_TEXT_CAPACITY> {
    let mut digits = [0u8; INT_TEXT_CAPACITY];
    let mut count = 0;
    let mut rest = value.unsigned_abs();
    loop {
        digits[count] = b'0' + (rest % 10) as u8;
        count += 1;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    let mut out = Fixed::new();
    if value < 0 {
        out.push(b'-');
    }
    for index in (0..count).rev() {
        out.push(digits[index]);
    }
    out
}

pub fn bool_text(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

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
