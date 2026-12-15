use core::cmp::Ordering;

use crate::Decimal;
use crate::text::Fixed;

#[cfg(test)]
mod tests;
mod wide;

use wide::Wide;

pub const MAX_DIGITS: u32 = 28;
pub const MAX_SCALE: u8 = 28;
pub const TEXT_CAPACITY: usize = 32;

const LIMIT: u128 = 10u128.pow(MAX_DIGITS);
const QUOTIENT_DIGITS: u32 = MAX_DIGITS + 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecimalError {
    TooLarge,
    ScaleAboveLimit,
    Inexact,
    DivisionByZero,
    PlacesOutOfRange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    HalfEven,
    HalfAwayFromZero,
}

pub type TextBuffer = Fixed<TEXT_CAPACITY>;

pub fn is_valid(value: Decimal) -> bool {
    value.coefficient < LIMIT && value.scale <= MAX_SCALE
}

pub fn from_int(value: i64) -> Decimal {
    Decimal {
        negative: value < 0,
        coefficient: u128::from(value.unsigned_abs()),
        scale: 0,
    }
}

pub fn negate(value: Decimal) -> Decimal {
    Decimal {
        negative: !value.negative && value.coefficient != 0,
        ..value
    }
}

fn is_negative(value: Decimal) -> bool {
    value.negative && value.coefficient != 0
}

fn scaled(coefficient: u128, shift: u32) -> Wide {
    let mut wide = Wide::from_u128(coefficient);
    let mut remaining = shift;
    while remaining > 0 {
        let step = remaining.min(19);
        wide = wide.multiply_small(10u64.pow(step));
        remaining -= step;
    }
    wide
}

fn fit(
    negative: bool,
    mut magnitude: Wide,
    mut scale: i32,
    inexact: bool,
    rounds: bool,
) -> Result<Decimal, DecimalError> {
    let digits = magnitude.digits();
    if digits > MAX_DIGITS && !rounds {
        return Err(if digits as i32 - scale > MAX_DIGITS as i32 {
            DecimalError::TooLarge
        } else {
            DecimalError::Inexact
        });
    }
    // A result that rounds keeps 28 significant digits or 28 decimal places, whichever gives
    // fewer digits ([types.decimal.precision]).
    let excess_scale = (scale - i32::from(MAX_SCALE)).max(0) as u32;
    let drop = digits
        .saturating_sub(MAX_DIGITS)
        .max(if rounds { excess_scale } else { 0 });
    if drop > 0 {
        let mut previous = 0u64;
        let mut below = inexact;
        for _ in 0..drop {
            let (quotient, digit) = magnitude.divide_small(10);
            below |= previous != 0;
            previous = digit;
            magnitude = quotient;
        }
        let round_up = previous > 5 || (previous == 5 && (below || magnitude.is_odd()));
        if round_up {
            magnitude = magnitude.add(Wide::from_u128(1));
        }
        scale -= drop as i32;
        if magnitude.digits() > MAX_DIGITS {
            magnitude = magnitude.divide_small(10).0;
            scale -= 1;
        }
    }
    let mut coefficient = magnitude.to_u128().ok_or(DecimalError::TooLarge)?;
    if scale < 0 {
        let shift = scale.unsigned_abs();
        if coefficient != 0 {
            if shift > MAX_DIGITS {
                return Err(DecimalError::TooLarge);
            }
            coefficient = coefficient
                .checked_mul(10u128.pow(shift))
                .filter(|product| *product < LIMIT)
                .ok_or(DecimalError::TooLarge)?;
        }
        scale = 0;
    }
    if scale > i32::from(MAX_SCALE) {
        return Err(DecimalError::ScaleAboveLimit);
    }
    Ok(Decimal {
        negative: negative && coefficient != 0,
        coefficient,
        scale: scale as u8,
    })
}

pub fn add(left: Decimal, right: Decimal) -> Result<Decimal, DecimalError> {
    let scale = left.scale.max(right.scale);
    let left_magnitude = scaled(left.coefficient, u32::from(scale - left.scale));
    let right_magnitude = scaled(right.coefficient, u32::from(scale - right.scale));
    let (negative, magnitude) = if is_negative(left) == is_negative(right) {
        (is_negative(left), left_magnitude.add(right_magnitude))
    } else if left_magnitude.compare(&right_magnitude) != Ordering::Less {
        (is_negative(left), left_magnitude.subtract(right_magnitude))
    } else {
        (is_negative(right), right_magnitude.subtract(left_magnitude))
    };
    fit(negative, magnitude, i32::from(scale), false, false)
}

pub fn subtract(left: Decimal, right: Decimal) -> Result<Decimal, DecimalError> {
    add(left, negate(right))
}

pub fn multiply(left: Decimal, right: Decimal) -> Result<Decimal, DecimalError> {
    let magnitude = Wide::multiply(left.coefficient, right.coefficient);
    let scale = i32::from(left.scale) + i32::from(right.scale);
    fit(
        is_negative(left) != is_negative(right),
        magnitude,
        scale,
        false,
        false,
    )
}

pub fn divide(left: Decimal, right: Decimal) -> Result<Decimal, DecimalError> {
    if right.coefficient == 0 {
        return Err(DecimalError::DivisionByZero);
    }
    let negative = is_negative(left) != is_negative(right);
    let ideal_scale = (i32::from(left.scale) - i32::from(right.scale)).max(0);
    if left.coefficient == 0 {
        return fit(false, Wide::ZERO, ideal_scale, false, true);
    }
    let left_digits = Wide::from_u128(left.coefficient).digits();
    let right_digits = Wide::from_u128(right.coefficient).digits();
    let shift = (QUOTIENT_DIGITS + right_digits).saturating_sub(left_digits);
    let dividend = scaled(left.coefficient, shift);
    let (mut quotient, remainder) = dividend.divide(right.coefficient);
    let mut scale = i32::from(left.scale) - i32::from(right.scale) + shift as i32;
    let exact = remainder == 0;
    if exact {
        while scale > ideal_scale {
            let (next, digit) = quotient.divide_small(10);
            if digit != 0 {
                break;
            }
            quotient = next;
            scale -= 1;
        }
    }
    fit(negative, quotient, scale, !exact, true)
}

pub fn compare(left: Decimal, right: Decimal) -> Ordering {
    match (is_negative(left), is_negative(right)) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (negative, _) => {
            let scale = left.scale.max(right.scale);
            let order = scaled(left.coefficient, u32::from(scale - left.scale))
                .compare(&scaled(right.coefficient, u32::from(scale - right.scale)));
            if negative { order.reverse() } else { order }
        }
    }
}

pub fn equals(left: Decimal, right: Decimal) -> bool {
    compare(left, right) == Ordering::Equal
}

pub fn round(value: Decimal, places: i64, mode: Rounding) -> Result<Decimal, DecimalError> {
    if !(0..=i64::from(MAX_SCALE)).contains(&places) {
        return Err(DecimalError::PlacesOutOfRange);
    }
    let places = places as u8;
    if places >= value.scale {
        let factor = 10u128.pow(u32::from(places - value.scale));
        let coefficient = value
            .coefficient
            .checked_mul(factor)
            .filter(|product| *product < LIMIT)
            .ok_or(DecimalError::TooLarge)?;
        return Ok(Decimal {
            negative: is_negative(value),
            coefficient,
            scale: places,
        });
    }
    let divisor = 10u128.pow(u32::from(value.scale - places));
    let quotient = value.coefficient / divisor;
    let remainder = value.coefficient % divisor;
    let round_up = match (remainder * 2).cmp(&divisor) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => match mode {
            Rounding::HalfEven => quotient % 2 == 1,
            Rounding::HalfAwayFromZero => true,
        },
    };
    let coefficient = quotient + u128::from(round_up);
    Ok(Decimal {
        negative: is_negative(value) && coefficient != 0,
        coefficient,
        scale: places,
    })
}

fn whole_part(value: Decimal) -> (u128, bool) {
    let divisor = 10u128.pow(u32::from(value.scale));
    (
        value.coefficient / divisor,
        !value.coefficient.is_multiple_of(divisor),
    )
}

pub fn truncate(value: Decimal) -> Decimal {
    let (whole, _) = whole_part(value);
    Decimal {
        negative: is_negative(value) && whole != 0,
        coefficient: whole,
        scale: 0,
    }
}

pub fn floor(value: Decimal) -> Decimal {
    let (whole, has_fraction) = whole_part(value);
    let coefficient = whole + u128::from(is_negative(value) && has_fraction);
    Decimal {
        negative: is_negative(value) && coefficient != 0,
        coefficient,
        scale: 0,
    }
}

pub fn ceil(value: Decimal) -> Decimal {
    let (whole, has_fraction) = whole_part(value);
    let coefficient = whole + u128::from(!is_negative(value) && has_fraction);
    Decimal {
        negative: is_negative(value) && coefficient != 0,
        coefficient,
        scale: 0,
    }
}

pub fn to_int(value: Decimal) -> Option<i64> {
    let (whole, has_fraction) = whole_part(value);
    if has_fraction {
        return None;
    }
    if is_negative(value) {
        let magnitude = i128::try_from(whole).ok()?;
        i64::try_from(-magnitude).ok()
    } else {
        i64::try_from(whole).ok()
    }
}

pub fn normalize(value: Decimal) -> Decimal {
    let mut coefficient = value.coefficient;
    let mut scale = value.scale;
    while scale > 0 && coefficient.is_multiple_of(10) {
        coefficient /= 10;
        scale -= 1;
    }
    Decimal {
        negative: is_negative(value) && coefficient != 0,
        coefficient,
        scale,
    }
}

pub const MAX: Decimal = Decimal {
    negative: false,
    coefficient: LIMIT - 1,
    scale: 0,
};

pub const MIN: Decimal = Decimal {
    negative: true,
    coefficient: LIMIT - 1,
    scale: 0,
};

fn digit_count(value: u128) -> i32 {
    value.ilog10() as i32 + 1
}

fn finest_scale(leading_exponent: i32) -> u32 {
    (i32::from(MAX_SCALE).min(MAX_DIGITS as i32 - 1 - leading_exponent)) as u32
}

fn at_scale(value: Decimal, scale: u32) -> u128 {
    value.coefficient * 10u128.pow(scale - u32::from(value.scale))
}

fn step_up(magnitude: Decimal) -> Option<Decimal> {
    if magnitude.coefficient == 0 {
        return Some(Decimal {
            negative: false,
            coefficient: 1,
            scale: MAX_SCALE,
        });
    }
    let value = normalize(magnitude);
    let leading = digit_count(value.coefficient) - 1 - i32::from(value.scale);
    let scale = finest_scale(leading);
    let coefficient = at_scale(value, scale) + 1;
    if coefficient < LIMIT {
        return Some(Decimal {
            negative: false,
            coefficient,
            scale: scale as u8,
        });
    }
    (scale > 0).then(|| Decimal {
        negative: false,
        coefficient: LIMIT / 10,
        scale: (scale - 1) as u8,
    })
}

fn step_down(magnitude: Decimal) -> Decimal {
    let value = normalize(magnitude);
    let leading = digit_count(value.coefficient) - 1 - i32::from(value.scale);
    let power_of_ten = 10u128.pow(value.coefficient.ilog10()) == value.coefficient;
    let scale = finest_scale(leading - i32::from(power_of_ten));
    Decimal {
        negative: false,
        coefficient: at_scale(value, scale) - 1,
        scale: scale as u8,
    }
}

pub fn next_up(value: Decimal) -> Option<Decimal> {
    if is_negative(value) {
        let below = step_down(negate(value));
        return Some(negate(below));
    }
    step_up(value)
}

pub fn next_down(value: Decimal) -> Option<Decimal> {
    if is_negative(value) {
        return step_up(negate(value)).map(negate);
    }
    if value.coefficient == 0 {
        return step_up(value).map(negate);
    }
    Some(step_down(value))
}

pub fn parse(text: &[u8]) -> Option<Decimal> {
    let (negative, rest) = match text.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, text),
    };
    let (integer, fraction) = match rest.iter().position(|byte| *byte == b'.') {
        Some(point) => (&rest[..point], Some(&rest[point + 1..])),
        None => (rest, None),
    };
    if integer.is_empty() || fraction.is_some_and(<[u8]>::is_empty) {
        return None;
    }
    let fraction = fraction.unwrap_or(&[]);
    if !integer.iter().chain(fraction).all(u8::is_ascii_digit) {
        return None;
    }
    if fraction.len() > usize::from(MAX_SCALE) {
        return None;
    }
    let mut coefficient: u128 = 0;
    let mut significant = 0u32;
    for digit in integer.iter().chain(fraction) {
        if significant == 0 && *digit == b'0' {
            continue;
        }
        significant += 1;
        if significant > MAX_DIGITS {
            return None;
        }
        coefficient = coefficient * 10 + u128::from(digit - b'0');
    }
    Some(Decimal {
        negative: negative && coefficient != 0,
        coefficient,
        scale: fraction.len() as u8,
    })
}

pub fn text(value: Decimal) -> TextBuffer {
    let mut digits = [0u8; 40];
    let mut count = 0;
    let mut rest = value.coefficient;
    loop {
        digits[count] = b'0' + (rest % 10) as u8;
        count += 1;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    let scale = usize::from(value.scale);
    let mut out = TextBuffer::new();
    if is_negative(value) {
        out.push(b'-');
    }
    if count > scale {
        for index in 0..count - scale {
            out.push(digits[count - 1 - index]);
        }
    } else {
        out.push(b'0');
    }
    if scale > 0 {
        out.push(b'.');
        for index in 0..scale {
            let position = scale - 1 - index;
            out.push(if position < count {
                digits[position]
            } else {
                b'0'
            });
        }
    }
    out
}
