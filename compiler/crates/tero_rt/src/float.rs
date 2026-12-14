use core::cmp::Ordering;

use tero_abi::{FloatOp, NumberResult, number_status};
use tero_num::text::{FLOAT_TEXT_CAPACITY, Fixed, UndecidedFloatText};

pub fn text(value: f64) -> Result<Fixed<FLOAT_TEXT_CAPACITY>, UndecidedFloatText> {
    tero_num::text::float_text(value)
}

pub fn operate(op: FloatOp, first: f64, second: f64) -> f64 {
    match op {
        FloatOp::Exp => libm::exp(first),
        FloatOp::Ln => libm::log(first),
        FloatOp::Power => libm::pow(first, second),
        FloatOp::Round => libm::round(first),
    }
}

pub fn operation(code: i32) -> Option<FloatOp> {
    [FloatOp::Exp, FloatOp::Ln, FloatOp::Power, FloatOp::Round]
        .into_iter()
        .find(|op| *op as i32 == code)
}

pub fn compare(left: f64, right: f64) -> i32 {
    let order = match (left.is_nan(), right.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => left.total_cmp(&right),
    };
    order as i32
}

fn is_float_text(bytes: &[u8]) -> bool {
    let mut at = usize::from(bytes.first() == Some(&b'-'));
    let digits = |at: &mut usize| {
        let start = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at > start
    };
    if !digits(&mut at) {
        return false;
    }
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        if !digits(&mut at) {
            return false;
        }
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        if !digits(&mut at) {
            return false;
        }
    }
    at == bytes.len()
}

pub fn parse(bytes: &[u8]) -> Option<f64> {
    if !is_float_text(bytes) {
        return None;
    }
    core::str::from_utf8(bytes)
        .ok()?
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

pub fn parse_result(bytes: &[u8]) -> NumberResult {
    match parse(bytes) {
        Some(value) => NumberResult {
            low: value.to_bits() as i64,
            high: 0,
            status: number_status::OK,
        },
        None => NumberResult {
            status: number_status::ABSENT,
            ..NumberResult::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_is_a_total_order_with_nan_last() {
        let ascending = [
            f64::NEG_INFINITY,
            -1.5,
            -0.0,
            0.0,
            1.5,
            f64::INFINITY,
            f64::NAN,
        ];
        for (first, left) in ascending.iter().enumerate() {
            for (second, right) in ascending.iter().enumerate() {
                assert_eq!(
                    compare(*left, *right),
                    (first as i32 - second as i32).signum(),
                    "{left} against {right}"
                );
            }
        }
    }

    #[test]
    fn every_nan_is_equal_and_after_infinity() {
        let negative_nan = -f64::NAN;
        assert_eq!(compare(negative_nan, f64::NAN), 0);
        assert_eq!(compare(negative_nan, f64::INFINITY), 1);
        assert_eq!(compare(f64::NEG_INFINITY, negative_nan), -1);
    }

    #[test]
    fn round_goes_half_away_from_zero() {
        assert_eq!(operate(FloatOp::Round, 2.5, 0.0), 3.0);
        assert_eq!(operate(FloatOp::Round, -2.5, 0.0), -3.0);
        assert_eq!(operate(FloatOp::Round, 0.49999999999999994, 0.0), 0.0);
        assert_eq!(
            operate(FloatOp::Round, -0.4, 0.0).to_bits(),
            (-0.0f64).to_bits()
        );
    }

    #[test]
    fn exp_ln_and_power_agree_with_the_platform_within_one_ulp_on_exact_cases() {
        assert_eq!(operate(FloatOp::Exp, 0.0, 0.0), 1.0);
        assert_eq!(operate(FloatOp::Ln, 1.0, 0.0), 0.0);
        assert_eq!(operate(FloatOp::Power, 2.0, 10.0), 1024.0);
        assert_eq!(operate(FloatOp::Ln, 0.0, 0.0), f64::NEG_INFINITY);
        assert!(operate(FloatOp::Ln, -1.0, 0.0).is_nan());
    }

    #[test]
    fn parse_follows_the_reference_form() {
        assert_eq!(parse(b"1.5"), Some(1.5));
        assert_eq!(parse(b"-2"), Some(-2.0));
        assert_eq!(parse(b"1e3"), Some(1000.0));
        assert_eq!(parse(b"1.5E-2"), Some(0.015));
        for rejected in [
            "", "-", "+1", " 1", "1 ", "1_0", ".5", "5.", "1e", "1e+", "NaN", "inf", "-inf",
            "infinity", "0x1p3", "1e999",
        ] {
            assert_eq!(parse(rejected.as_bytes()), None, "{rejected:?}");
        }
    }

    #[test]
    fn text_refuses_only_nan_and_the_infinities() {
        assert_eq!(text(2.5).expect("plain").as_str(), "2.5");
        assert_eq!(text(-0.125).expect("plain").as_str(), "-0.125");
        assert_eq!(text(f64::NAN), Err(UndecidedFloatText::NotANumber));
        assert_eq!(text(f64::INFINITY), Err(UndecidedFloatText::Infinity));
        assert_eq!(text(3.0).unwrap().as_str(), "3.0");
        assert_eq!(text(-0.0).unwrap().as_str(), "-0.0");
        assert_eq!(text(1000.0).unwrap().as_str(), "1000.0");
        assert_eq!(text(1e21).unwrap().as_str(), "1.0e21");
        assert_eq!(text(1.5e-10).unwrap().as_str(), "1.5e-10");
        assert_eq!(text(1.5e300).unwrap().as_str(), "1.5e300");
    }

    #[test]
    fn text_reads_back_through_parse_as_the_same_value() {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut values = vec![
            0.0,
            -0.0,
            f64::MAX,
            f64::MIN,
            f64::MIN_POSITIVE,
            f64::from_bits(1),
        ];
        for _ in 0..100_000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            values.push(f64::from_bits(state));
        }
        for exponent in -320..=308 {
            values.push(1.5 * 10f64.powi(exponent));
        }
        for value in values.into_iter().filter(|value| value.is_finite()) {
            let written = text(value).expect("a finite value has text");
            let read = parse(written.as_str().as_bytes()).expect("Float.parse accepts the text");
            assert_eq!(read.to_bits(), value.to_bits(), "{}", written.as_str());
        }
    }
}
