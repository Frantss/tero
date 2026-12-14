use tero_abi::{NumberResult, number_status};

use crate::platform::Platform;
use crate::runtime::{Runtime, Stop};

pub fn parse(text: &[u8]) -> Option<i64> {
    let digits = text.strip_prefix(b"-").unwrap_or(text);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    core::str::from_utf8(text).ok()?.parse().ok()
}

pub fn sum(items: impl Iterator<Item = i64>) -> Option<i64> {
    let mut total: i64 = 0;
    for item in items {
        total = total.checked_add(item)?;
    }
    Some(total)
}

pub fn parse_result(text: &[u8]) -> NumberResult {
    match parse(text) {
        Some(value) => NumberResult {
            low: value,
            high: 0,
            status: number_status::OK,
        },
        None => NumberResult {
            status: number_status::ABSENT,
            ..NumberResult::default()
        },
    }
}

pub fn sum_result(items: impl Iterator<Item = i64>) -> NumberResult {
    match sum(items) {
        Some(total) => NumberResult {
            low: total,
            high: 0,
            status: number_status::OK,
        },
        None => NumberResult {
            status: number_status::DEFECT,
            ..NumberResult::default()
        },
    }
}

impl<P: Platform> Runtime<P> {
    pub fn write_text(&self, bytes: &[u8], site: i32) -> Result<(), Stop> {
        self.require_initialised()?;
        let length = bytes.len() as u32;
        let top = self.stack_top();
        let fits = u64::from(top.sp) + u64::from(length) <= u64::from(top.limit);
        let start = if fits {
            top.sp
        } else {
            self.link_segment(length, site)?
        };
        self.platform.store_bytes(start, bytes);
        let mut top = self.stack_top();
        top.sp = start + length;
        self.set_stack_top(top);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_an_optional_minus_and_digits_only() {
        assert_eq!(parse(b"42"), Some(42));
        assert_eq!(parse(b"-42"), Some(-42));
        assert_eq!(parse(b"007"), Some(7));
        assert_eq!(parse(b"-0"), Some(0));
        for rejected in ["", "-", "+1", " 1", "1 ", "1_0", "1.0", "0x10", "--1", "٣"] {
            assert_eq!(parse(rejected.as_bytes()), None, "{rejected:?}");
        }
    }

    #[test]
    fn parse_refuses_values_outside_the_int_range() {
        assert_eq!(parse(b"9223372036854775807"), Some(i64::MAX));
        assert_eq!(parse(b"-9223372036854775808"), Some(i64::MIN));
        assert_eq!(parse(b"9223372036854775808"), None);
        assert_eq!(parse(b"-9223372036854775809"), None);
    }

    #[test]
    fn sum_is_checked() {
        assert_eq!(sum([].into_iter()), Some(0));
        assert_eq!(sum([1, 2, 3].into_iter()), Some(6));
        assert_eq!(sum([i64::MAX, 1].into_iter()), None);
        assert_eq!(sum([i64::MAX, 1, -1].into_iter()), None);
        assert_eq!(sum([i64::MIN, -1].into_iter()), None);
        assert_eq!(sum([i64::MAX, i64::MIN].into_iter()), Some(-1));
    }

    #[test]
    fn results_carry_their_status() {
        assert_eq!(parse_result(b"5").status, number_status::OK);
        assert_eq!(parse_result(b"x").status, number_status::ABSENT);
        assert_eq!(
            sum_result([i64::MAX, 1].into_iter()).status,
            number_status::DEFECT
        );
    }
}
