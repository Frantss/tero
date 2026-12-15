use core::cmp::Ordering;

use super::*;

type Big = Vec<u8>;

fn big_trim(mut digits: Big) -> Big {
    while digits.last() == Some(&0) {
        digits.pop();
    }
    digits
}

fn big_from(value: u128) -> Big {
    let mut digits = Vec::new();
    let mut rest = value;
    while rest > 0 {
        digits.push((rest % 10) as u8);
        rest /= 10;
    }
    digits
}

fn big_compare(left: &Big, right: &Big) -> Ordering {
    if left.len() != right.len() {
        return left.len().cmp(&right.len());
    }
    for index in (0..left.len()).rev() {
        if left[index] != right[index] {
            return left[index].cmp(&right[index]);
        }
    }
    Ordering::Equal
}

fn big_add(left: &Big, right: &Big) -> Big {
    let mut out = Vec::new();
    let mut carry = 0;
    for index in 0..left.len().max(right.len()) {
        let sum =
            left.get(index).copied().unwrap_or(0) + right.get(index).copied().unwrap_or(0) + carry;
        out.push(sum % 10);
        carry = sum / 10;
    }
    if carry > 0 {
        out.push(carry);
    }
    big_trim(out)
}

fn big_subtract(left: &Big, right: &Big) -> Big {
    let mut out = Vec::new();
    let mut borrow = 0i8;
    for (index, digit) in left.iter().enumerate() {
        let mut difference = *digit as i8 - right.get(index).copied().unwrap_or(0) as i8 - borrow;
        borrow = 0;
        if difference < 0 {
            difference += 10;
            borrow = 1;
        }
        out.push(difference as u8);
    }
    big_trim(out)
}

fn big_multiply(left: &Big, right: &Big) -> Big {
    let mut out = vec![0u32; left.len() + right.len() + 1];
    for (i, a) in left.iter().enumerate() {
        for (j, b) in right.iter().enumerate() {
            out[i + j] += u32::from(*a) * u32::from(*b);
        }
    }
    let mut carry = 0;
    let mut digits = Vec::new();
    for cell in out {
        let total = cell + carry;
        digits.push((total % 10) as u8);
        carry = total / 10;
    }
    big_trim(digits)
}

fn big_shift(value: &Big, places: usize) -> Big {
    if value.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0; places];
    out.extend(value);
    out
}

fn big_divide(dividend: &Big, divisor: &Big) -> (Big, Big) {
    let mut quotient = vec![0u8; dividend.len()];
    let mut remainder: Big = Vec::new();
    for index in (0..dividend.len()).rev() {
        remainder.insert(0, dividend[index]);
        remainder = big_trim(remainder);
        while big_compare(&remainder, divisor) != Ordering::Less {
            remainder = big_subtract(&remainder, divisor);
            quotient[index] += 1;
        }
    }
    (big_trim(quotient), remainder)
}

fn big_text(value: &Big) -> String {
    if value.is_empty() {
        return "0".to_string();
    }
    value
        .iter()
        .rev()
        .map(|digit| (b'0' + digit) as char)
        .collect()
}

fn expected_fit(
    negative: bool,
    magnitude: &Big,
    scale: i32,
    inexact: bool,
    rounds: bool,
) -> Result<Decimal, DecimalError> {
    if magnitude.is_empty() {
        if scale > 28 && !rounds {
            return Err(DecimalError::ScaleAboveLimit);
        }
        return Ok(Decimal {
            negative: false,
            coefficient: 0,
            scale: scale.clamp(0, 28) as u8,
        });
    }
    let mut digits: Vec<u8> = big_text(magnitude).bytes().collect();
    let mut scale = scale;
    if digits.len() > 28 && !rounds {
        return Err(if digits.len() as i32 - scale > 28 {
            DecimalError::TooLarge
        } else {
            DecimalError::Inexact
        });
    }
    let excess = if rounds && scale > 28 {
        (scale - 28) as usize
    } else {
        0
    };
    let drop = digits.len().saturating_sub(28).max(excess);
    if drop > 0 {
        while digits.len() <= drop {
            digits.insert(0, b'0');
        }
        let tail = digits.split_off(digits.len() - drop);
        let first = tail[0] - b'0';
        let rest_nonzero = inexact || tail[1..].iter().any(|digit| *digit != b'0');
        let last_odd = (digits[digits.len() - 1] - b'0') % 2 == 1;
        let up = first > 5 || (first == 5 && (rest_nonzero || last_odd));
        scale -= tail.len() as i32;
        if up {
            let mut index = digits.len();
            loop {
                if index == 0 {
                    digits.insert(0, b'1');
                    break;
                }
                index -= 1;
                if digits[index] == b'9' {
                    digits[index] = b'0';
                } else {
                    digits[index] += 1;
                    break;
                }
            }
        }
        let significant = digits.iter().skip_while(|digit| **digit == b'0').count();
        if significant > 28 {
            digits.pop();
            scale -= 1;
        }
    }
    if scale < 0 {
        digits.extend(std::iter::repeat_n(b'0', (-scale) as usize));
        scale = 0;
        if digits.len() > 28 {
            return Err(DecimalError::TooLarge);
        }
    }
    if scale > 28 {
        return Err(DecimalError::ScaleAboveLimit);
    }
    let coefficient: u128 = std::str::from_utf8(&digits).unwrap().parse().unwrap();
    Ok(Decimal {
        negative: negative && coefficient != 0,
        coefficient,
        scale: scale as u8,
    })
}

fn signed(value: Decimal) -> (bool, Big) {
    (
        value.negative && value.coefficient != 0,
        big_from(value.coefficient),
    )
}

fn oracle_add(left: Decimal, right: Decimal) -> Result<Decimal, DecimalError> {
    let scale = left.scale.max(right.scale);
    let (left_negative, left_digits) = signed(left);
    let (right_negative, right_digits) = signed(right);
    let left_big = big_shift(&left_digits, usize::from(scale - left.scale));
    let right_big = big_shift(&right_digits, usize::from(scale - right.scale));
    let (negative, magnitude) = if left_negative == right_negative {
        (left_negative, big_add(&left_big, &right_big))
    } else if big_compare(&left_big, &right_big) != Ordering::Less {
        (left_negative, big_subtract(&left_big, &right_big))
    } else {
        (right_negative, big_subtract(&right_big, &left_big))
    };
    expected_fit(negative, &magnitude, i32::from(scale), false, false)
}

fn oracle_multiply(left: Decimal, right: Decimal) -> Result<Decimal, DecimalError> {
    let (left_negative, left_digits) = signed(left);
    let (right_negative, right_digits) = signed(right);
    let magnitude = big_multiply(&left_digits, &right_digits);
    expected_fit(
        left_negative != right_negative,
        &magnitude,
        i32::from(left.scale) + i32::from(right.scale),
        false,
        false,
    )
}

fn oracle_divide(left: Decimal, right: Decimal) -> Result<Decimal, DecimalError> {
    let (left_negative, left_digits) = signed(left);
    let (right_negative, right_digits) = signed(right);
    let extra = 70;
    let (mut quotient, remainder) = big_divide(&big_shift(&left_digits, extra), &right_digits);
    let mut scale = i32::from(left.scale) - i32::from(right.scale) + extra as i32;
    let ideal = (i32::from(left.scale) - i32::from(right.scale)).max(0);
    let exact = remainder.is_empty();
    if exact {
        while scale > ideal && quotient.first().is_none_or(|digit| *digit == 0) {
            quotient = if quotient.is_empty() {
                quotient
            } else {
                quotient[1..].to_vec()
            };
            scale -= 1;
        }
    }
    expected_fit(
        left_negative != right_negative,
        &quotient,
        scale,
        !exact,
        true,
    )
}

fn oracle_round(value: Decimal, places: u8, half_up: bool) -> Result<Decimal, DecimalError> {
    let digits = big_from(value.coefficient);
    if places >= value.scale {
        let widened = big_shift(&digits, usize::from(places - value.scale));
        if widened.len() > 28 {
            return Err(DecimalError::TooLarge);
        }
        return expected_fit(value.negative, &widened, i32::from(places), false, true);
    }
    let divisor = big_shift(&big_from(1), usize::from(value.scale - places));
    let (quotient, remainder) = big_divide(&digits, &divisor);
    let twice = big_add(&remainder, &remainder);
    let up = match big_compare(&twice, &divisor) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => half_up || quotient.first().is_some_and(|digit| digit % 2 == 1),
    };
    let rounded = if up {
        big_add(&quotient, &big_from(1))
    } else {
        quotient
    };
    expected_fit(value.negative, &rounded, i32::from(places), false, true)
}

fn oracle_compare(left: Decimal, right: Decimal) -> Ordering {
    let scale = left.scale.max(right.scale);
    let (left_negative, left_digits) = signed(left);
    let (right_negative, right_digits) = signed(right);
    let left_big = big_shift(&left_digits, usize::from(scale - left.scale));
    let right_big = big_shift(&right_digits, usize::from(scale - right.scale));
    match (left_negative, right_negative) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (true, true) => big_compare(&right_big, &left_big),
        (false, false) => big_compare(&left_big, &right_big),
    }
}

fn oracle_text(value: Decimal) -> String {
    let digits = big_text(&big_from(value.coefficient));
    let scale = usize::from(value.scale);
    let sign = if value.negative && value.coefficient != 0 {
        "-"
    } else {
        ""
    };
    if scale == 0 {
        return format!("{sign}{digits}");
    }
    let padded = format!("{digits:0>width$}", width = scale + 1);
    let split = padded.len() - scale;
    format!("{sign}{}.{}", &padded[..split], &padded[split..])
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    fn decimal(&mut self) -> Decimal {
        const EDGES: [u128; 10] = [
            0,
            1,
            5,
            9,
            25,
            125,
            5 * 10u128.pow(26),
            2 * 10u128.pow(27),
            10u128.pow(27),
            10u128.pow(28) - 1,
        ];
        let coefficient = if self.below(10) == 0 {
            EDGES[self.below(EDGES.len() as u64) as usize]
        } else {
            let digits = if self.below(3) == 0 {
                1 + self.below(6) as u32
            } else {
                1 + self.below(28) as u32
            };
            let wide = (u128::from(self.next()) << 64) | u128::from(self.next());
            wide % 10u128.pow(digits)
        };
        let scale = if self.below(4) == 0 {
            self.below(4) as u8
        } else {
            self.below(29) as u8
        };
        Decimal {
            negative: self.below(2) == 1,
            coefficient,
            scale,
        }
    }
}

const CASES: usize = 20_000;

fn dec(negative: bool, coefficient: u128, scale: u8) -> Decimal {
    Decimal {
        negative,
        coefficient,
        scale,
    }
}

fn shown(value: Result<Decimal, DecimalError>) -> String {
    match value {
        Ok(value) => text(value).as_str().to_string(),
        Err(error) => format!("{error:?}"),
    }
}

fn parsed(text: &str) -> Decimal {
    parse(text.as_bytes()).unwrap()
}

#[test]
fn addition_agrees_with_exact_big_integer_arithmetic() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..CASES {
        let (left, right) = (rng.decimal(), rng.decimal());
        assert_eq!(
            add(left, right),
            oracle_add(left, right),
            "{left:?} + {right:?}"
        );
    }
}

#[test]
fn subtraction_agrees_with_exact_big_integer_arithmetic() {
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    for _ in 0..CASES {
        let (left, right) = (rng.decimal(), rng.decimal());
        let negated = Decimal {
            negative: !right.negative && right.coefficient != 0,
            ..right
        };
        assert_eq!(
            subtract(left, right),
            oracle_add(left, negated),
            "{left:?} - {right:?}"
        );
    }
}

#[test]
fn multiplication_agrees_with_exact_big_integer_arithmetic() {
    let mut rng = Rng(0xA076_1D64_78BD_642F);
    for _ in 0..CASES {
        let (left, right) = (rng.decimal(), rng.decimal());
        assert_eq!(
            multiply(left, right),
            oracle_multiply(left, right),
            "{left:?} * {right:?}"
        );
    }
}

#[test]
fn division_agrees_with_long_division_in_big_integers() {
    let mut rng = Rng(0xE703_7ED1_A0B4_28DB);
    let mut tested = 0;
    for _ in 0..CASES {
        let (left, right) = (rng.decimal(), rng.decimal());
        if right.coefficient == 0 {
            assert_eq!(divide(left, right), Err(DecimalError::DivisionByZero));
            continue;
        }
        tested += 1;
        assert_eq!(
            divide(left, right),
            oracle_divide(left, right),
            "{left:?} / {right:?}"
        );
    }
    assert!(tested > CASES * 9 / 10);
}

#[test]
fn rounding_agrees_with_big_integer_division_for_both_modes() {
    let mut rng = Rng(0x8EBC_6AF0_9C88_C6E3);
    for _ in 0..CASES {
        let value = rng.decimal();
        let places = rng.below(29) as u8;
        assert_eq!(
            round(value, i64::from(places), Rounding::HalfEven),
            oracle_round(value, places, false),
            "round {value:?} {places}"
        );
        assert_eq!(
            round(value, i64::from(places), Rounding::HalfAwayFromZero),
            oracle_round(value, places, true),
            "round_half_up {value:?} {places}"
        );
    }
}

#[test]
fn comparison_and_equality_follow_numeric_value() {
    let mut rng = Rng(0x5899_65CC_7537_4CC3);
    for _ in 0..CASES {
        let (left, right) = (rng.decimal(), rng.decimal());
        let expected = oracle_compare(left, right);
        assert_eq!(compare(left, right), expected, "{left:?} {right:?}");
        assert_eq!(equals(left, right), expected == Ordering::Equal);
    }
}

#[test]
fn text_agrees_with_digit_string_formatting_and_parses_back_with_the_scale() {
    let mut rng = Rng(0x1D8E_4E27_C47D_124F);
    for _ in 0..CASES {
        let value = rng.decimal();
        let written = text(value);
        assert_eq!(written.as_str(), oracle_text(value));
        let reread = parse(written.as_bytes()).unwrap();
        assert_eq!(reread.coefficient, value.coefficient);
        assert_eq!(reread.scale, value.scale);
        assert_eq!(reread.negative, value.negative && value.coefficient != 0);
    }
}

#[test]
fn floor_ceil_and_truncate_leave_no_decimal_places() {
    let mut rng = Rng(0x4F6C_DD1D_2545_F491);
    for _ in 0..CASES {
        let value = rng.decimal();
        let (floor_value, ceil_value, truncated) = (floor(value), ceil(value), truncate(value));
        for result in [floor_value, ceil_value, truncated] {
            assert_eq!(result.scale, 0);
            assert!(is_valid(result));
        }
        assert_ne!(compare(floor_value, value), Ordering::Greater);
        assert_ne!(compare(ceil_value, value), Ordering::Less);
        let one = dec(false, 1, 0);
        assert!(compare(subtract(value, floor_value).unwrap(), one) == Ordering::Less);
        assert!(compare(subtract(ceil_value, value).unwrap(), one) == Ordering::Less);
        let toward_zero = if value.negative {
            ceil_value
        } else {
            floor_value
        };
        assert!(equals(toward_zero, truncated));
    }
}

#[test]
fn the_reference_examples_hold() {
    assert_eq!(
        shown(divide(parsed("1.0"), parsed("3.0"))),
        "0.3333333333333333333333333333"
    );
    assert_eq!(shown(round(parsed("2.345"), 2, Rounding::HalfEven)), "2.34");
    assert_eq!(shown(round(parsed("2.5"), 2, Rounding::HalfEven)), "2.50");
    assert_eq!(
        shown(round(parsed("2.345"), 2, Rounding::HalfAwayFromZero)),
        "2.35"
    );
    assert_eq!(
        shown(round(parsed("-2.345"), 2, Rounding::HalfAwayFromZero)),
        "-2.35"
    );
    assert_eq!(shown(Ok(floor(parsed("2.7")))), "2");
    assert_eq!(shown(Ok(normalize(parsed("1.50")))), "1.5");
    assert_eq!(shown(Ok(normalize(parsed("2.00")))), "2");
    assert!(equals(parsed("2.5"), parsed("2.50")));
    assert_eq!(to_int(parsed("2.00")), Some(2));
    assert_eq!(to_int(parsed("2.5")), None);
}

#[test]
fn the_scale_is_kept_by_exact_operations() {
    assert_eq!(shown(add(parsed("2.50"), parsed("1.5"))), "4.00");
    assert_eq!(shown(multiply(parsed("2.5"), parsed("2.0"))), "5.00");
    assert_eq!(shown(subtract(parsed("1.50"), parsed("1.5"))), "0.00");
    assert_eq!(shown(add(parsed("0.1"), parsed("0.2"))), "0.3");
    assert_eq!(shown(divide(parsed("10.0"), parsed("4.0"))), "2.5");
    assert_eq!(shown(divide(parsed("100.00"), parsed("4.0"))), "25.0");
    assert_eq!(shown(divide(parsed("1.0"), parsed("4.0"))), "0.25");
    assert_eq!(shown(divide(parsed("6.0"), parsed("3.0"))), "2");
}

#[test]
fn rounding_ties_go_to_even_or_away_from_zero() {
    let cases = [
        ("0.5", "0", "1"),
        ("1.5", "2", "2"),
        ("2.5", "2", "3"),
        ("-0.5", "0", "-1"),
        ("-1.5", "-2", "-2"),
        ("-2.5", "-2", "-3"),
        ("0.25", "0", "0"),
        ("0.75", "1", "1"),
    ];
    for (input, even, away) in cases {
        assert_eq!(
            shown(round(parsed(input), 0, Rounding::HalfEven)),
            even,
            "{input}"
        );
        assert_eq!(
            shown(round(parsed(input), 0, Rounding::HalfAwayFromZero)),
            away,
            "{input}"
        );
    }
}

#[test]
fn division_rounds_the_28th_digit_half_to_even() {
    assert_eq!(
        shown(divide(parsed("2.0"), parsed("3.0"))),
        "0.6666666666666666666666666667"
    );
    assert_eq!(
        shown(divide(parsed("1.0"), parsed("7.0"))),
        "0.1428571428571428571428571429"
    );
    assert_eq!(
        shown(divide(parsed("10.0"), parsed("3.0"))),
        "3.333333333333333333333333333"
    );
    assert_eq!(
        shown(divide(parsed("-1.0"), parsed("3.0"))),
        "-0.3333333333333333333333333333"
    );
}

#[test]
fn the_twenty_eight_digit_boundary_is_exact_then_unsupported_then_fails() {
    let nines = dec(false, 10u128.pow(28) - 1, 0);
    assert_eq!(add(nines, dec(false, 1, 0)), Err(DecimalError::TooLarge));
    assert_eq!(
        multiply(nines, dec(false, 10, 0)),
        Err(DecimalError::TooLarge)
    );
    assert_eq!(
        shown(multiply(nines, dec(false, 1, 0))),
        "9999999999999999999999999999"
    );
    assert_eq!(
        add(parsed("99999999999999999999999999.99"), parsed("0.01")),
        Err(DecimalError::Inexact)
    );
    assert_eq!(
        add(parsed("999999999999999999999999999.9"), parsed("0.15")),
        Err(DecimalError::Inexact)
    );
    assert_eq!(
        multiply(
            parsed("1.000000000000000000000000001"),
            parsed("1.000000000000000000000000001")
        ),
        Err(DecimalError::Inexact)
    );
    assert_eq!(
        shown(add(parsed("9999999999999999999999999.99"), parsed("0.01"))),
        "10000000000000000000000000.00"
    );
}

#[test]
fn a_division_keeps_28_digits_or_28_decimal_places_whichever_gives_fewer() {
    assert_eq!(
        shown(divide(parsed("1.0"), parsed("3000.0"))),
        "0.0003333333333333333333333333"
    );
    assert_eq!(
        shown(divide(parsed("1.0"), parsed("30.0"))),
        "0.0333333333333333333333333333"
    );
    assert_eq!(
        shown(divide(parsed("1.0"), parsed("3.0"))),
        "0.3333333333333333333333333333"
    );
    assert_eq!(
        shown(divide(parsed("1.0"), parsed("300000000000000000000.0"))),
        "0.0000000000000000000033333333"
    );
}

#[test]
fn an_exact_result_needing_a_scale_above_28_does_not_fit() {
    assert_eq!(
        multiply(parsed("0.0000000000000000000000000001"), parsed("0.5")),
        Err(DecimalError::ScaleAboveLimit)
    );
}

#[test]
fn rounding_to_places_outside_0_to_28_is_refused() {
    assert_eq!(
        round(parsed("1.5"), -1, Rounding::HalfEven),
        Err(DecimalError::PlacesOutOfRange)
    );
    assert_eq!(
        round(parsed("1.5"), 29, Rounding::HalfEven),
        Err(DecimalError::PlacesOutOfRange)
    );
    assert_eq!(
        round(dec(false, 10u128.pow(28) - 1, 0), 1, Rounding::HalfEven),
        Err(DecimalError::TooLarge)
    );
}

#[test]
fn parse_accepts_only_the_form_of_the_reference() {
    for good in [
        "0",
        "-0",
        "7",
        "-7",
        "007",
        "2.50",
        "-2.50",
        "0.0000000000000000000000000001",
    ] {
        assert!(parse(good.as_bytes()).is_some(), "{good}");
    }
    for bad in [
        "",
        "-",
        ".5",
        "5.",
        "+5",
        "1e3",
        " 1",
        "1 ",
        "1_0",
        "--1",
        "1.2.3",
        "0x1",
        "12345678901234567890123456789",
        "0.00000000000000000000000000001",
    ] {
        assert!(parse(bad.as_bytes()).is_none(), "{bad}");
    }
    assert_eq!(shown(Ok(parsed("2.50"))), "2.50");
    assert_eq!(parsed("2.50").scale, 2);
    assert_eq!(shown(Ok(parsed("-0.0"))), "0.0");
    assert!(parse(b"9999999999999999999999999999").is_some());
}

#[test]
fn integer_conversions_cover_the_ends_of_the_range() {
    assert_eq!(shown(Ok(from_int(i64::MIN))), "-9223372036854775808");
    assert_eq!(to_int(from_int(i64::MIN)), Some(i64::MIN));
    assert_eq!(to_int(from_int(i64::MAX)), Some(i64::MAX));
    assert_eq!(to_int(dec(false, 9_223_372_036_854_775_808, 0)), None);
    assert_eq!(to_int(dec(true, 9_223_372_036_854_775_809, 0)), None);
    assert_eq!(
        to_int(dec(true, 92_233_720_368_547_758_080, 1)),
        Some(i64::MIN)
    );
}

fn same_value(left: Decimal, right: &str) -> bool {
    equals(left, parsed(right))
}

#[test]
fn the_neighbours_of_zero_are_one_unit_in_the_last_place_on_each_side() {
    let up = next_up(parsed("0.0")).unwrap();
    let down = next_down(parsed("-0.00")).unwrap();
    assert_eq!(text(up).as_str(), "0.0000000000000000000000000001");
    assert_eq!(text(down).as_str(), "-0.0000000000000000000000000001");
}

#[test]
fn the_gap_around_a_value_depends_on_how_many_digits_it_has() {
    let cases = [
        (
            "1.0",
            "1.000000000000000000000000001",
            "0.9999999999999999999999999999",
        ),
        (
            "0.5",
            "0.5000000000000000000000000001",
            "0.4999999999999999999999999999",
        ),
        (
            "10",
            "10.00000000000000000000000001",
            "9.999999999999999999999999999",
        ),
        (
            "0.1",
            "0.1000000000000000000000000001",
            "0.0999999999999999999999999999",
        ),
        (
            "0.0000000000000000000000000001",
            "0.0000000000000000000000000002",
            "0.0",
        ),
        (
            "123456789.5",
            "123456789.5000000000000000001",
            "123456789.4999999999999999999",
        ),
    ];
    for (start, above, below) in cases {
        let value = parsed(start);
        assert!(
            same_value(next_up(value).unwrap(), above),
            "up from {start}"
        );
        assert!(
            same_value(next_down(value).unwrap(), below),
            "down from {start}"
        );
    }
}

#[test]
fn the_neighbours_of_a_negative_value_mirror_the_positive_ones() {
    assert!(same_value(
        next_up(parsed("-1.0")).unwrap(),
        "-0.9999999999999999999999999999"
    ));
    assert!(same_value(
        next_down(parsed("-1.0")).unwrap(),
        "-1.000000000000000000000000001"
    ));
    assert!(same_value(
        next_up(parsed("-0.0000000000000000000000000001")).unwrap(),
        "0.0"
    ));
}

#[test]
fn the_limits_have_no_neighbour_outside() {
    assert_eq!(next_up(MAX), None);
    assert_eq!(next_down(MIN), None);
    assert!(same_value(
        next_down(MAX).unwrap(),
        "9999999999999999999999999998"
    ));
    assert!(same_value(
        next_up(MIN).unwrap(),
        "-9999999999999999999999999998"
    ));
    assert!(same_value(
        next_up(parsed("9999999999999999999999999998")).unwrap(),
        "9999999999999999999999999999"
    ));
}

#[test]
fn each_neighbour_is_valid_strictly_beyond_and_undone_by_the_other_direction() {
    let coefficients = [
        1u128,
        5,
        9,
        10,
        99,
        100,
        12_345,
        999_999_999,
        10u128.pow(14),
        10u128.pow(27),
        LIMIT - 1,
        LIMIT / 3,
    ];
    for coefficient in coefficients {
        for scale in 0..=MAX_SCALE {
            for negative in [false, true] {
                let value = Decimal {
                    negative,
                    coefficient,
                    scale,
                };
                if let Some(up) = next_up(value) {
                    assert!(is_valid(up), "{value:?} up {up:?}");
                    assert_eq!(compare(up, value), Ordering::Greater, "{value:?} up");
                    assert!(equals(next_down(up).unwrap(), value), "{value:?} up down");
                }
                if let Some(down) = next_down(value) {
                    assert!(is_valid(down), "{value:?} down {down:?}");
                    assert_eq!(compare(down, value), Ordering::Less, "{value:?} down");
                    assert!(equals(next_up(down).unwrap(), value), "{value:?} down up");
                }
            }
        }
    }
}
