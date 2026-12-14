use core::cmp::Ordering;

use tero_abi::{
    DECIMAL_COEFFICIENT_HIGH_MASK, DECIMAL_SCALE_MASK, DECIMAL_SCALE_SHIFT, DECIMAL_SIGN_BIT,
    DecimalOp, NumberResult, number_status,
};
use tero_num::Decimal;
use tero_num::decimal::{self as arithmetic, DecimalError, Rounding, TextBuffer};

pub fn unpack(low: i64, high: i64) -> Decimal {
    let low = low as u64;
    let high = high as u64;
    Decimal {
        negative: high & DECIMAL_SIGN_BIT != 0,
        coefficient: u128::from(low) | (u128::from(high & DECIMAL_COEFFICIENT_HIGH_MASK) << 64),
        scale: ((high >> DECIMAL_SCALE_SHIFT) & DECIMAL_SCALE_MASK) as u8,
    }
}

pub fn pack(value: Decimal) -> (i64, i64) {
    let low = value.coefficient as u64;
    let high = ((value.coefficient >> 64) as u64 & DECIMAL_COEFFICIENT_HIGH_MASK)
        | (u64::from(value.scale) << DECIMAL_SCALE_SHIFT)
        | if value.negative { DECIMAL_SIGN_BIT } else { 0 };
    (low as i64, high as i64)
}

pub fn operation(code: i32) -> Option<DecimalOp> {
    [
        DecimalOp::Add,
        DecimalOp::Subtract,
        DecimalOp::Multiply,
        DecimalOp::Divide,
        DecimalOp::Round,
        DecimalOp::Floor,
        DecimalOp::Ceil,
        DecimalOp::Truncate,
        DecimalOp::ToInt,
        DecimalOp::Normalize,
    ]
    .into_iter()
    .find(|op| *op as i32 == code)
}

fn decimal_result(result: Result<Decimal, DecimalError>) -> NumberResult {
    match result {
        Ok(value) => whole(value),
        Err(DecimalError::DivisionByZero) => status_only(number_status::BROKEN),
        Err(_) => status_only(number_status::DEFECT),
    }
}

fn whole(value: Decimal) -> NumberResult {
    let (low, high) = pack(value);
    NumberResult {
        low,
        high,
        status: number_status::OK,
    }
}

fn status_only(status: i32) -> NumberResult {
    NumberResult {
        status,
        ..NumberResult::default()
    }
}

pub fn operate(op: DecimalOp, first: (i64, i64), second: (i64, i64)) -> NumberResult {
    let left = unpack(first.0, first.1);
    let right = unpack(second.0, second.1);
    match op {
        DecimalOp::Add => decimal_result(arithmetic::add(left, right)),
        DecimalOp::Subtract => decimal_result(arithmetic::subtract(left, right)),
        DecimalOp::Multiply => decimal_result(arithmetic::multiply(left, right)),
        DecimalOp::Divide => decimal_result(arithmetic::divide(left, right)),
        DecimalOp::Round => decimal_result(arithmetic::round(left, second.0, Rounding::HalfEven)),
        DecimalOp::Floor => whole(arithmetic::floor(left)),
        DecimalOp::Ceil => whole(arithmetic::ceil(left)),
        DecimalOp::Truncate => whole(arithmetic::truncate(left)),
        DecimalOp::Normalize => whole(arithmetic::normalize(left)),
        DecimalOp::ToInt => match arithmetic::to_int(left) {
            Some(value) => NumberResult {
                low: value,
                high: 0,
                status: number_status::OK,
            },
            None => status_only(number_status::ABSENT),
        },
    }
}

pub fn compare(first: (i64, i64), second: (i64, i64)) -> i32 {
    match arithmetic::compare(unpack(first.0, first.1), unpack(second.0, second.1)) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

pub fn text(value: (i64, i64)) -> TextBuffer {
    arithmetic::text(unpack(value.0, value.1))
}

pub fn parse_result(bytes: &[u8]) -> NumberResult {
    match arithmetic::parse(bytes) {
        Some(value) => whole(value),
        None => status_only(number_status::ABSENT),
    }
}

pub fn sum_result(items: impl Iterator<Item = (i64, i64)>) -> NumberResult {
    let mut total: Option<Decimal> = None;
    for (low, high) in items {
        let item = unpack(low, high);
        total = Some(match total {
            None => item,
            Some(running) => match arithmetic::add(running, item) {
                Ok(sum) => sum,
                Err(_) => return status_only(number_status::DEFECT),
            },
        });
    }
    whole(total.unwrap_or(Decimal {
        negative: false,
        coefficient: 0,
        scale: 1,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(text: &str) -> (i64, i64) {
        pack(arithmetic::parse(text.as_bytes()).expect("a decimal"))
    }

    fn shown(result: NumberResult) -> (i32, std::string::String) {
        let text = arithmetic::text(unpack(result.low, result.high));
        (result.status, text.as_str().into())
    }

    #[test]
    fn words_round_trip_the_extremes() {
        let largest = Decimal {
            negative: true,
            coefficient: 10u128.pow(28) - 1,
            scale: 28,
        };
        for value in [
            largest,
            Decimal {
                negative: false,
                coefficient: 0,
                scale: 0,
            },
            Decimal {
                negative: false,
                coefficient: u128::from(u64::MAX),
                scale: 5,
            },
            Decimal {
                negative: false,
                coefficient: 1u128 << 64,
                scale: 1,
            },
        ] {
            let (low, high) = pack(value);
            assert_eq!(unpack(low, high), value);
        }
    }

    #[test]
    fn the_layout_matches_the_abi() {
        let (low, high) = pack(Decimal {
            negative: true,
            coefficient: (3u128 << 64) | 9,
            scale: 2,
        });
        assert_eq!(low, 9);
        assert_eq!(high as u64, DECIMAL_SIGN_BIT | (2 << 32) | 3);
    }

    #[test]
    fn arithmetic_matches_the_shared_code() {
        let sum = operate(DecimalOp::Add, decimal("1.10"), decimal("2.205"));
        assert_eq!(shown(sum), (number_status::OK, "3.305".into()));
        let quotient = operate(DecimalOp::Divide, decimal("1.0"), decimal("3.0"));
        assert_eq!(
            shown(quotient),
            (number_status::OK, "0.3333333333333333333333333333".into())
        );
    }

    #[test]
    fn a_result_too_large_is_a_defect_and_division_by_zero_is_a_bug() {
        let largest = decimal("9999999999999999999999999999");
        assert_eq!(
            operate(DecimalOp::Add, largest, decimal("1")).status,
            number_status::DEFECT
        );
        assert_eq!(
            operate(DecimalOp::Divide, decimal("1"), decimal("0")).status,
            number_status::BROKEN
        );
        assert_eq!(
            operate(DecimalOp::Round, decimal("1.5"), (29, 0)).status,
            number_status::DEFECT
        );
    }

    #[test]
    fn an_exact_result_needing_more_than_28_digits_is_a_defect_not_a_rounded_value() {
        let digits = [
            ("999999999999999999999999999.9", "0.15"),
            ("99999999999999999999999999.99", "0.01"),
        ];
        for (first, second) in digits {
            for op in [DecimalOp::Add, DecimalOp::Subtract] {
                let second = if op == DecimalOp::Subtract {
                    decimal(&format!("-{second}"))
                } else {
                    decimal(second)
                };
                assert_eq!(
                    operate(op, decimal(first), second).status,
                    number_status::DEFECT,
                    "{first}"
                );
            }
        }
        assert_eq!(
            operate(
                DecimalOp::Multiply,
                decimal("1.000000000000000000000000001"),
                decimal("1.000000000000000000000000001")
            )
            .status,
            number_status::DEFECT
        );
        assert_eq!(
            sum_result([decimal("999999999999999999999999999.9"), decimal("0.15")].into_iter())
                .status,
            number_status::DEFECT
        );
    }

    #[test]
    fn round_floor_ceil_truncate_and_to_int() {
        assert_eq!(
            shown(operate(DecimalOp::Round, decimal("2.345"), (2, 0))).1,
            "2.34"
        );
        assert_eq!(
            shown(operate(DecimalOp::Floor, decimal("-2.5"), (0, 0))).1,
            "-3"
        );
        assert_eq!(
            shown(operate(DecimalOp::Ceil, decimal("2.1"), (0, 0))).1,
            "3"
        );
        assert_eq!(
            shown(operate(DecimalOp::Truncate, decimal("-2.9"), (0, 0))).1,
            "-2"
        );
        assert_eq!(operate(DecimalOp::ToInt, decimal("2.00"), (0, 0)).low, 2);
        assert_eq!(
            operate(DecimalOp::ToInt, decimal("2.5"), (0, 0)).status,
            number_status::ABSENT
        );
    }

    #[test]
    fn normalize_gives_equal_values_one_form() {
        let one = operate(DecimalOp::Normalize, decimal("1.50"), (0, 0));
        let other = operate(DecimalOp::Normalize, decimal("1.5"), (0, 0));
        assert_eq!((one.low, one.high), (other.low, other.high));
        assert_eq!(shown(one), (number_status::OK, "1.5".into()));
        let zero = operate(DecimalOp::Normalize, decimal("0.00"), (0, 0));
        assert_eq!(shown(zero).1, "0");
    }

    #[test]
    fn compare_is_by_value_not_by_scale() {
        assert_eq!(compare(decimal("1.0"), decimal("1.00")), 0);
        assert_eq!(compare(decimal("-1"), decimal("0")), -1);
        assert_eq!(compare(decimal("10"), decimal("9.99")), 1);
    }

    #[test]
    fn sum_of_nothing_is_zero_with_one_decimal_place() {
        let empty = sum_result([].into_iter());
        assert_eq!(shown(empty), (number_status::OK, "0.0".into()));
        let some = sum_result([decimal("1.5"), decimal("2.25")].into_iter());
        assert_eq!(shown(some), (number_status::OK, "3.75".into()));
        let largest = decimal("9999999999999999999999999999");
        assert_eq!(
            sum_result([largest, decimal("1")].into_iter()).status,
            number_status::DEFECT
        );
    }

    #[test]
    fn parse_keeps_the_scale() {
        assert_eq!(
            shown(parse_result(b"2.50")),
            (number_status::OK, "2.50".into())
        );
        assert_eq!(parse_result(b"1e3").status, number_status::ABSENT);
        assert_eq!(parse_result(b"").status, number_status::ABSENT);
    }
}
