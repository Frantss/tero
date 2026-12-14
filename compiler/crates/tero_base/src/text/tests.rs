use super::*;
use crate::calendar::days_from_civil;
use crate::{CalendarDate, DurationValue, TimeOfDay, TimeValue, Value};

fn date(year: i32, month: u8, day: u8) -> CalendarDate {
    CalendarDate { year, month, day }
}

fn time(hour: u8, minute: u8, second: u8, nanosecond: u32) -> TimeOfDay {
    TimeOfDay {
        hour,
        minute,
        second,
        nanosecond,
    }
}

fn shown(value: TimeValue) -> String {
    time_value_text(&value)
}

fn duration(set: impl FnOnce(&mut DurationValue)) -> String {
    let mut value = DurationValue::default();
    set(&mut value);
    shown(TimeValue::Duration(value))
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

#[test]
fn int_text_covers_both_ends_of_the_range() {
    for (value, expected) in [
        (0, "0"),
        (7, "7"),
        (-7, "-7"),
        (1_000_000, "1000000"),
        (i64::MAX, "9223372036854775807"),
        (i64::MIN, "-9223372036854775808"),
    ] {
        assert_eq!(int_text(value).as_str(), expected);
    }
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..50_000 {
        let value = rng.next() as i64;
        assert_eq!(int_text(value).as_str(), value.to_string());
    }
}

fn read_back(shortest: &ShortestDigits) -> f64 {
    let mut text = String::new();
    if shortest.negative {
        text.push('-');
    }
    text.push((b'0' + shortest.digits[0]) as char);
    if shortest.count > 1 {
        text.push('.');
        for digit in &shortest.digits()[1..] {
            text.push((b'0' + digit) as char);
        }
    }
    text.push_str(&format!("e{}", shortest.exponent));
    text.parse().unwrap()
}

#[test]
fn shortest_digits_read_back_as_the_same_float_and_no_shorter_text_does() {
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    let mut checked = 0;
    let mut values = vec![
        0.1,
        0.2,
        0.3,
        1.0 / 3.0,
        2.5,
        1e21,
        1e-7,
        5e-324,
        f64::MAX,
        f64::MIN_POSITIVE,
        123456.789,
        0.1 + 0.2,
        100.0,
        4.35,
        9007199254740993.0,
    ];
    for _ in 0..200_000 {
        values.push(f64::from_bits(rng.next()));
    }
    for _ in 0..50_000 {
        values.push((rng.next() % 1_000_000) as f64 / 1000.0);
    }
    for value in values {
        if !value.is_finite() {
            assert_eq!(shortest_digits(value), None);
            continue;
        }
        let shortest = shortest_digits(value).unwrap();
        assert_eq!(
            read_back(&shortest).to_bits(),
            value.abs().copysign(read_back(&shortest)).to_bits()
        );
        assert_eq!(read_back(&shortest).abs().to_bits(), value.abs().to_bits());
        if shortest.count > 1 && value != 0.0 {
            let shorter = format!("{:.*e}", shortest.count - 2, value.abs());
            assert_ne!(
                shorter.parse::<f64>().unwrap().to_bits(),
                value.abs().to_bits(),
                "{value:e}"
            );
        }
        checked += 1;
    }
    assert!(checked > 240_000);
}

fn float_parse_accepts(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let mut at = usize::from(bytes.first() == Some(&b'-'));
    let digits = |at: &mut usize| {
        let start = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at > start
    };
    if !digits(&mut at) {
        return None;
    }
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        if !digits(&mut at) {
            return None;
        }
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        if !digits(&mut at) {
            return None;
        }
    }
    if at != bytes.len() {
        return None;
    }
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn shortest_accepted_length(value: f64) -> usize {
    let magnitude = value.abs();
    let sign = usize::from(value.is_sign_negative());
    let shortest = shortest_digits(value).unwrap();
    let digits: String = shortest
        .digits()
        .iter()
        .map(|digit| char::from(b'0' + digit))
        .collect();
    let count = digits.len() as i32;
    let mut best = usize::MAX;
    for before in 0..=count {
        let whole = if before == 0 {
            "0".to_string()
        } else {
            digits[..before as usize].to_string()
        };
        let fraction = &digits[before as usize..];
        let shift = shortest.exponent + 1 - before;
        let mut candidates = Vec::new();
        let mut scientific = whole.clone();
        if !fraction.is_empty() {
            scientific.push('.');
            scientific.push_str(fraction);
        }
        if shift != 0 {
            scientific.push_str(&format!("e{shift}"));
        }
        candidates.push(scientific);
        if fraction.is_empty() && shift > 0 {
            candidates.push(format!("{whole}{}", "0".repeat(shift as usize)));
        }
        if before == 0 && shift < 0 {
            candidates.push(format!("0.{}{fraction}", "0".repeat((-shift) as usize)));
        }
        for candidate in candidates {
            if float_parse_accepts(&candidate)
                .is_some_and(|read| read.to_bits() == magnitude.to_bits())
            {
                best = best.min(candidate.len());
            }
        }
    }
    best + sign
}

#[test]
fn float_text_gives_the_shortest_text_that_float_parse_reads_back() {
    for (value, expected) in [
        (0.0, "0"),
        (-0.0, "-0"),
        (1.0, "1"),
        (-3.0, "-3"),
        (100.0, "100"),
        (1000.0, "1e3"),
        (1e6, "1e6"),
        (12345678.0, "12345678"),
        (1200000.0, "12e5"),
        (0.1, "0.1"),
        (2.5, "2.5"),
        (-2.5, "-2.5"),
        (0.01, "0.01"),
        (0.001, "1e-3"),
        (0.0001, "1e-4"),
        (1234567.5, "1234567.5"),
        (3.25159, "3.25159"),
        (0.1 + 0.2, "0.30000000000000004"),
        (-0.0625, "-0.0625"),
        (1.5e-10, "15e-11"),
        (1.5e300, "15e299"),
        (5e-324, "5e-324"),
        (f64::MAX, "17976931348623157e292"),
        (f64::MIN_POSITIVE, "22250738585072014e-324"),
    ] {
        assert_eq!(float_text(value).unwrap().as_str(), expected, "{value:e}");
    }
    assert_eq!(float_text(f64::NAN), Err(UndecidedFloatText::NotANumber));
    assert_eq!(float_text(f64::INFINITY), Err(UndecidedFloatText::Infinity));
    assert_eq!(
        float_text(f64::NEG_INFINITY),
        Err(UndecidedFloatText::Infinity)
    );
}

#[test]
fn written_float_text_reads_back_as_the_same_value_and_no_accepted_text_is_shorter() {
    let mut rng = Rng(0xA076_1D64_78BD_642F);
    let mut values = vec![
        0.0,
        -0.0,
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE,
        -f64::MIN_POSITIVE,
        f64::from_bits(1),
        f64::from_bits(0x000F_FFFF_FFFF_FFFF),
        f64::EPSILON,
        9007199254740993.0,
        1e21,
        1e22,
        1e23,
        123456789012345680.0,
    ];
    for exponent in -330..=310 {
        for mantissa in [1.0, 1.5, 9.99, 4.35] {
            values.push(mantissa * 10f64.powi(exponent));
        }
    }
    for _ in 0..100_000 {
        values.push(f64::from_bits(rng.next()));
    }
    for _ in 0..100_000 {
        values.push((rng.next() % 20_000_000) as f64 / 1_000.0 - 10_000.0);
    }
    let mut written = 0;
    for value in values {
        if !value.is_finite() {
            continue;
        }
        let text = float_text(value).unwrap();
        let read = float_parse_accepts(text.as_str())
            .unwrap_or_else(|| panic!("Float.parse rejects {}", text.as_str()));
        assert_eq!(read.to_bits(), value.to_bits(), "{}", text.as_str());
        assert_eq!(
            text.as_str().len(),
            shortest_accepted_length(value),
            "{value:e}: {}",
            text.as_str()
        );
        written += 1;
    }
    assert!(written > 200_000);
}

#[test]
fn time_text_is_temporals_default_to_string() {
    let epoch_2026_12_14_08 = i128::from(days_from_civil(2026, 12, 14))
        * NANOSECONDS_PER_DAY_FOR_TESTS
        + 8 * 3_600_000_000_000;
    assert_eq!(
        shown(TimeValue::Instant {
            epoch_nanoseconds: epoch_2026_12_14_08
        }),
        "2026-12-14T08:00:00Z"
    );
    assert_eq!(
        shown(TimeValue::ZonedDateTime {
            epoch_nanoseconds: epoch_2026_12_14_08,
            offset_seconds: 3600,
            zone: "Europe/Madrid".to_string(),
        }),
        "2026-12-14T09:00:00+01:00[Europe/Madrid]"
    );
    assert_eq!(
        shown(TimeValue::DateTime(date(2026, 12, 14), time(9, 0, 0, 0))),
        "2026-12-14T09:00:00"
    );
    assert_eq!(shown(TimeValue::Date(date(2026, 12, 14))), "2026-12-14");
    assert_eq!(shown(TimeValue::Time(time(9, 0, 0, 0))), "09:00:00");
    assert_eq!(
        shown(TimeValue::Time(time(9, 0, 30, 500_000_000))),
        "09:00:30.5"
    );
    assert_eq!(
        shown(TimeValue::Time(time(9, 0, 30, 123_456_789))),
        "09:00:30.123456789"
    );
    assert_eq!(
        shown(TimeValue::Time(time(0, 0, 0, 1))),
        "00:00:00.000000001"
    );
    assert_eq!(
        shown(TimeValue::YearMonth {
            year: 2026,
            month: 12
        }),
        "2026-12"
    );
    assert_eq!(shown(TimeValue::MonthDay { month: 12, day: 14 }), "12-14");
    assert_eq!(
        shown(TimeValue::TimeZone("Europe/Madrid".to_string())),
        "Europe/Madrid"
    );
}

const NANOSECONDS_PER_DAY_FOR_TESTS: i128 = 86_400_000_000_000;

#[test]
fn an_instant_before_the_epoch_and_a_negative_offset_are_written_in_full() {
    assert_eq!(
        shown(TimeValue::Instant {
            epoch_nanoseconds: -1
        }),
        "1969-12-31T23:59:59.999999999Z"
    );
    assert_eq!(
        shown(TimeValue::ZonedDateTime {
            epoch_nanoseconds: 0,
            offset_seconds: -(5 * 3600 + 30 * 60),
            zone: "-05:30".to_string(),
        }),
        "1969-12-31T18:30:00-05:30[-05:30]"
    );
}

#[test]
fn years_outside_0000_to_9999_have_a_sign_and_six_digits() {
    assert_eq!(shown(TimeValue::Date(date(275760, 9, 13))), "+275760-09-13");
    assert_eq!(
        shown(TimeValue::Date(date(-271821, 4, 19))),
        "-271821-04-19"
    );
    assert_eq!(shown(TimeValue::Date(date(10000, 1, 1))), "+010000-01-01");
    assert_eq!(shown(TimeValue::Date(date(0, 1, 1))), "0000-01-01");
    assert_eq!(
        shown(TimeValue::YearMonth { year: -1, month: 3 }),
        "-000001-03"
    );
}

#[test]
fn durations_keep_their_units_unbalanced() {
    assert_eq!(duration(|d| d.minutes = 90), "PT90M");
    assert_eq!(
        duration(|d| {
            d.hours = 2;
            d.minutes = 30;
        }),
        "PT2H30M"
    );
    assert_eq!(
        duration(|d| {
            d.years = 1;
            d.months = 2;
            d.days = 10;
        }),
        "P1Y2M10D"
    );
    assert_eq!(duration(|d| d.seconds = -5), "-PT5S");
    assert_eq!(duration(|_| {}), "PT0S");
    assert_eq!(duration(|d| d.weeks = 2), "P2W");
    assert_eq!(duration(|d| d.days = 1), "P1D");
    assert_eq!(duration(|d| d.hours = 24), "PT24H");
    assert_eq!(duration(|d| d.seconds = 7200), "PT7200S");
    assert_eq!(duration(|d| d.milliseconds = 1500), "PT1.5S");
    assert_eq!(duration(|d| d.milliseconds = 500), "PT0.5S");
    assert_eq!(duration(|d| d.nanoseconds = 1), "PT0.000000001S");
    assert_eq!(
        duration(|d| {
            d.hours = 1;
            d.seconds = 30;
        }),
        "PT1H30S"
    );
    assert_eq!(
        duration(|d| {
            d.days = -1;
            d.hours = -2;
        }),
        "-P1DT2H"
    );
    assert_eq!(
        duration(|d| d.seconds = i64::MIN),
        "-PT9223372036854775808S"
    );
}

#[test]
fn interpolation_text_follows_the_reference_for_each_printable_value() {
    let text = |value: Value| interpolation_text(&value);
    assert_eq!(text(Value::Int(-42)), Ok("-42".to_string()));
    assert_eq!(text(Value::Bool(true)), Ok("true".to_string()));
    assert_eq!(text(Value::Bool(false)), Ok("false".to_string()));
    assert_eq!(
        text(Value::String("a b".to_string())),
        Ok("a b".to_string())
    );
    assert_eq!(
        text(Value::Decimal(crate::Decimal {
            negative: false,
            coefficient: 250,
            scale: 2
        })),
        Ok("2.50".to_string())
    );
    assert_eq!(text(Value::Float(1.5)), Ok("1.5".to_string()));
    assert_eq!(text(Value::Float(2.0)), Ok("2".to_string()));
    assert_eq!(
        text(Value::Float(f64::NAN)),
        Err(TextError::Float(UndecidedFloatText::NotANumber))
    );
    assert_eq!(text(Value::Unit), Err(TextError::NotPrintable));
    assert_eq!(
        text(Value::Array(vec![].into())),
        Err(TextError::NotPrintable)
    );
    assert_eq!(
        text(Value::Time(TimeValue::Date(date(2026, 12, 14)))),
        Ok("2026-12-14".to_string())
    );
}

#[test]
fn float_literal_text_writes_valid_tero_literals_without_an_exponent() {
    for (value, expected) in [
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (2.0, "2.0"),
        (0.5, "0.5"),
        (-0.0625, "-0.0625"),
        (1000.0, "1_000.0"),
        (1234567.5, "1_234_567.5"),
        (123456789012.0, "123_456_789_012.0"),
        (0.001, "0.001"),
        (1.5e-10, "0.00000000015"),
    ] {
        assert_eq!(
            float_literal_text(value).unwrap().as_str(),
            expected,
            "{value:e}"
        );
    }
    assert_eq!(
        float_literal_text(f64::NAN),
        Err(UndecidedFloatText::NotANumber)
    );
    assert_eq!(
        float_literal_text(f64::NEG_INFINITY),
        Err(UndecidedFloatText::Infinity)
    );
    for far in [1e30, 5e-324, f64::MAX, 1e-40] {
        assert_eq!(
            float_literal_text(far),
            Err(UndecidedFloatText::NoLiteralForm),
            "{far:e}"
        );
    }
}

#[test]
fn float_literal_text_reads_back_as_the_same_value() {
    let mut rng = Rng(0xC2B2_AE3D_27D4_EB4F);
    let mut written = 0;
    for _ in 0..200_000 {
        let value = match rng.next() % 3 {
            0 => (rng.next() % 20_000_000) as f64 / 1_000.0 - 10_000.0,
            1 => (rng.next() % 1_000_000_000) as f64 * 1e-6,
            _ => f64::from_bits(rng.next()),
        };
        if let Ok(text) = float_literal_text(value) {
            let plain: String = text.as_str().chars().filter(|c| *c != '_').collect();
            assert_eq!(plain.parse::<f64>().unwrap().to_bits(), value.to_bits());
            assert!(!plain.contains('e') && plain.contains('.'));
            written += 1;
        }
    }
    assert!(written > 100_000);
}
