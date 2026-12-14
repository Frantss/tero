use core::fmt::Write;

use super::Fixed;

pub const FLOAT_TEXT_CAPACITY: usize = 40;
const MAX_SHORTEST_DIGITS: usize = 17;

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
    NoLiteralForm,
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

const EXPONENT_FROM: i32 = 21;
const EXPONENT_BELOW: i32 = -6;

pub fn float_text(value: f64) -> Result<Fixed<FLOAT_TEXT_CAPACITY>, UndecidedFloatText> {
    if value.is_nan() {
        return Err(UndecidedFloatText::NotANumber);
    }
    let Some(shortest) = shortest_digits(value) else {
        return Err(UndecidedFloatText::Infinity);
    };
    let digits = shortest.digits();
    let exponent = shortest.exponent;
    let mut out = Fixed::new();
    if shortest.negative {
        out.push(b'-');
    }
    let push_digits = |out: &mut Fixed<FLOAT_TEXT_CAPACITY>, digits: &[u8]| {
        for digit in digits {
            out.push(b'0' + digit);
        }
    };
    if !(EXPONENT_BELOW..EXPONENT_FROM).contains(&exponent) {
        push_digits(&mut out, &digits[..1]);
        out.push(b'.');
        if digits.len() > 1 {
            push_digits(&mut out, &digits[1..]);
        } else {
            out.push(b'0');
        }
        out.push(b'e');
        if exponent < 0 {
            out.push(b'-');
        }
        push_number(&mut out, exponent.unsigned_abs());
    } else if exponent >= 0 {
        let whole = exponent as usize + 1;
        if digits.len() <= whole {
            push_digits(&mut out, digits);
            for _ in digits.len()..whole {
                out.push(b'0');
            }
            out.push(b'.');
            out.push(b'0');
        } else {
            push_digits(&mut out, &digits[..whole]);
            out.push(b'.');
            push_digits(&mut out, &digits[whole..]);
        }
    } else {
        out.push(b'0');
        out.push(b'.');
        for _ in 0..(-exponent - 1) {
            out.push(b'0');
        }
        push_digits(&mut out, digits);
    }
    Ok(out)
}

fn push_number(out: &mut Fixed<FLOAT_TEXT_CAPACITY>, number: u32) {
    let mut divisor = 1u32;
    while number / divisor >= 10 {
        divisor *= 10;
    }
    while divisor > 0 {
        out.push(b'0' + ((number / divisor) % 10) as u8);
        divisor /= 10;
    }
}

pub fn float_literal_text(value: f64) -> Result<Fixed<FLOAT_TEXT_CAPACITY>, UndecidedFloatText> {
    if value.is_nan() {
        return Err(UndecidedFloatText::NotANumber);
    }
    let Some(shortest) = shortest_digits(value) else {
        return Err(UndecidedFloatText::Infinity);
    };
    let digits = shortest.digits();
    let exponent = shortest.exponent;
    let whole_count = if exponent >= 0 {
        exponent as usize + 1
    } else {
        1
    };
    let fraction_zeros = if exponent < 0 {
        (-exponent - 1) as usize
    } else {
        0
    };
    let fraction_digits = if exponent >= 0 {
        digits.len().saturating_sub(whole_count)
    } else {
        digits.len()
    };
    let fraction_count = (fraction_zeros + fraction_digits).max(1);
    let groups = (whole_count - 1) / 3;
    let length = usize::from(shortest.negative) + whole_count + groups + 1 + fraction_count;
    if length > FLOAT_TEXT_CAPACITY - 1 {
        return Err(UndecidedFloatText::NoLiteralForm);
    }
    let digit_at = |index: usize| digits.get(index).copied().unwrap_or(0);
    let mut out = Fixed::new();
    if shortest.negative {
        out.push(b'-');
    }
    for position in 0..whole_count {
        if position > 0 && (whole_count - position).is_multiple_of(3) {
            out.push(b'_');
        }
        let digit = if exponent >= 0 { digit_at(position) } else { 0 };
        out.push(b'0' + digit);
    }
    out.push(b'.');
    if fraction_count == 1 && fraction_zeros == 0 && fraction_digits == 0 {
        out.push(b'0');
    } else if exponent >= 0 {
        for digit in &digits[whole_count..] {
            out.push(b'0' + digit);
        }
    } else {
        for _ in 0..fraction_zeros {
            out.push(b'0');
        }
        for digit in digits {
            out.push(b'0' + digit);
        }
    }
    Ok(out)
}
