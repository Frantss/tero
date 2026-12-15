use std::cmp::Ordering;

use tero_base::{Decimal, decimal};

#[derive(Clone, Copy, Debug)]
pub(super) struct ByValue(pub Decimal);

impl PartialEq for ByValue {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ByValue {}

impl PartialOrd for ByValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ByValue {
    fn cmp(&self, other: &Self) -> Ordering {
        decimal::compare(self.0, other.0)
    }
}

pub(super) fn literal(value: Decimal) -> String {
    let text = decimal::text(value);
    let text = text.as_str();
    let (sign, unsigned) = text
        .strip_prefix('-')
        .map_or(("", text), |rest| ("-", rest));
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i != 0 && (whole.len() - i).is_multiple_of(3) {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    let fraction = if fraction.is_empty() { "0" } else { fraction };
    format!("{sign}{grouped}.{fraction}d")
}

pub(super) fn shortest_from(start: Decimal, below: Option<Decimal>) -> Decimal {
    let fits = |candidate: Decimal| {
        below.is_none_or(|end| decimal::compare(candidate, end) == Ordering::Less)
    };
    for scale in 0..=u32::from(decimal::MAX_SCALE) {
        if let Some(candidate) = round_up(start, scale)
            && fits(candidate)
        {
            return candidate;
        }
    }
    start
}

fn round_up(value: Decimal, scale: u32) -> Option<Decimal> {
    let value = decimal::normalize(value);
    if u32::from(value.scale) <= scale {
        return Some(value);
    }
    let divisor = 10u128.pow(u32::from(value.scale) - scale);
    let kept = value.coefficient / divisor;
    let coefficient = if value.negative || value.coefficient.is_multiple_of(divisor) {
        kept
    } else {
        kept + 1
    };
    let candidate = Decimal {
        negative: value.negative && coefficient != 0,
        coefficient,
        scale: scale as u8,
    };
    decimal::is_valid(candidate).then_some(candidate)
}
