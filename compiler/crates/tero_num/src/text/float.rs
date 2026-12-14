use core::fmt::Write;

use super::Fixed;

pub const FLOAT_TEXT_CAPACITY: usize = 40;
const MAX_SHORTEST_DIGITS: usize = 17;
const PLAIN_SMALLEST_EXPONENT: i32 = -3;
const PLAIN_LARGEST_EXPONENT: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShortestDigits {
    pub negative: bool,
    pub digits: [u8; MAX_SHORTEST_DIGITS],
    pub count: usize,
    pub exponent: i32,
}

impl ShortestDigits {
    pub fn digits(&self) -> &[u8] {
        &self.digits[..self.count]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndecidedFloatText {
    NotANumber,
    Infinity,
    WholeNumber,
    Exponent,
}

pub fn shortest_digits(value: f64) -> Option<ShortestDigits> {
    if !value.is_finite() {
        return None;
    }
    let mut scientific = Fixed::<32>::new();
    write!(scientific, "{:e}", value.abs()).ok()?;
    let text = scientific.as_str();
    let (mantissa, exponent) = text.split_once('e')?;
    let mut digits = [0u8; MAX_SHORTEST_DIGITS];
    let mut count = 0;
    for byte in mantissa.bytes().filter(u8::is_ascii_digit) {
        digits[count] = byte - b'0';
        count += 1;
    }
    Some(ShortestDigits {
        negative: value.is_sign_negative(),
        digits,
        count,
        exponent: exponent.parse().ok()?,
    })
}

pub fn float_text(value: f64) -> Result<Fixed<FLOAT_TEXT_CAPACITY>, UndecidedFloatText> {
    if value.is_nan() {
        return Err(UndecidedFloatText::NotANumber);
    }
    let Some(shortest) = shortest_digits(value) else {
        return Err(UndecidedFloatText::Infinity);
    };
    let digits = shortest.digits();
    let exponent = shortest.exponent;
    if value == 0.0 || (exponent >= 0 && digits.len() as i32 <= exponent + 1) {
        return Err(UndecidedFloatText::WholeNumber);
    }
    if !(PLAIN_SMALLEST_EXPONENT..=PLAIN_LARGEST_EXPONENT).contains(&exponent) {
        return Err(UndecidedFloatText::Exponent);
    }
    let mut out = Fixed::new();
    if shortest.negative {
        out.push(b'-');
    }
    if exponent < 0 {
        out.push(b'0');
        out.push(b'.');
        for _ in 0..(-exponent - 1) {
            out.push(b'0');
        }
        for digit in digits {
            out.push(b'0' + digit);
        }
    } else {
        let whole = exponent as usize + 1;
        for digit in &digits[..whole] {
            out.push(b'0' + digit);
        }
        out.push(b'.');
        for digit in &digits[whole..] {
            out.push(b'0' + digit);
        }
    }
    Ok(out)
}
