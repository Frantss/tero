use tero_base::Decimal;
use tero_rules::{lexical, types};

use crate::scan::{Rejection, Scanned, skip_while, word_byte_at, word_end};
use crate::token::TokenKind;

const MAX_INT_MAGNITUDE: u128 = 1 << 63;
const MAX_DECIMAL_DIGITS: usize = 28;

fn rejected(end: usize, rejection: Rejection) -> Scanned {
    Scanned {
        end,
        outcome: Err(rejection),
    }
}

fn is_digit_or_underscore(byte: u8) -> bool {
    byte.is_ascii_digit() || byte == b'_'
}

fn is_grouped(integer_text: &str) -> bool {
    let mut groups = integer_text.split('_');
    let first = groups.next().unwrap_or("");
    (1..=3).contains(&first.len()) && groups.all(|group| group.len() == 3)
}

fn int_magnitude(digits: &str) -> Option<u64> {
    let magnitude = digits.parse::<u128>().ok()?;
    if magnitude > MAX_INT_MAGNITUDE {
        return None;
    }
    u64::try_from(magnitude).ok()
}

fn decimal_value(integer_digits: &str, fraction_digits: &str) -> Option<Decimal> {
    let all_digits = format!("{integer_digits}{fraction_digits}");
    let significant = all_digits.trim_start_matches('0');
    if significant.len() > MAX_DECIMAL_DIGITS {
        return None;
    }
    let coefficient = if significant.is_empty() {
        0
    } else {
        significant.parse::<u128>().ok()?
    };
    let scale = u8::try_from(fraction_digits.len()).ok()?;
    Some(Decimal {
        negative: false,
        coefficient,
        scale,
    })
}

fn float_value(integer_digits: &str, fraction_digits: &str, exponent: &str) -> Option<f64> {
    let value = format!("{integer_digits}.{fraction_digits}{exponent}")
        .parse::<f64>()
        .ok()?;
    value.is_finite().then_some(value)
}

pub(crate) fn scan_number(text: &str, start: usize) -> Scanned {
    let bytes = text.as_bytes();
    let integer_end = skip_while(bytes, start, is_digit_or_underscore);
    let integer_text = &text[start..integer_end];
    let mut cursor = integer_end;
    let mut fraction: Option<(usize, usize)> = None;
    if bytes.get(cursor) == Some(&b'.') {
        match bytes.get(cursor + 1) {
            Some(byte) if byte.is_ascii_digit() => {
                let fraction_end = skip_while(bytes, cursor + 1, is_digit_or_underscore);
                fraction = Some((cursor + 1, fraction_end));
                cursor = fraction_end;
            }
            Some(b'f' | b'd') if !word_byte_at(text, cursor + 2) => {
                let end = cursor + 2;
                return rejected(
                    end,
                    Rejection::broken(
                        lexical::number::FRACTION_FORM,
                        start,
                        end,
                        format!(
                            "`{}` has no fraction: write at least one digit after the point, as in `{}0{}`",
                            &text[start..end],
                            &text[start..cursor + 1],
                            &text[cursor + 1..end]
                        ),
                    ),
                );
            }
            _ => {}
        }
    }
    if fraction.is_none()
        && integer_text == "0"
        && matches!(
            bytes.get(cursor),
            Some(b'x' | b'X' | b'o' | b'O' | b'b' | b'B')
        )
        && word_byte_at(text, cursor + 1)
    {
        let end = word_end(text, cursor);
        return rejected(
            end,
            Rejection::broken(
                lexical::number::BASES,
                start,
                end,
                format!(
                    "`{}` has a base prefix, and numbers are written in decimal",
                    &text[start..end]
                ),
            ),
        );
    }
    let mut exponent: Option<&str> = None;
    if let Some(stop) = exponent_end(bytes, cursor) {
        exponent = Some(&text[cursor..stop]);
        cursor = stop;
    }
    let word_stop = word_end(text, cursor);
    if word_stop == cursor {
        return missing_suffix(text, start, cursor);
    }
    let suffix = match &text[cursor..word_stop] {
        "i" => b'i',
        "f" => b'f',
        "d" => b'd',
        word => return bad_suffix(text, start, cursor, word_stop, word, fraction.is_some()),
    };
    let literal = &text[start..word_stop];
    let fraction_text = fraction.map(|(from, to)| &text[from..to]);
    Scanned {
        end: word_stop,
        outcome: number_outcome(
            literal,
            integer_text,
            fraction_text,
            exponent,
            suffix,
            start,
            word_stop,
        ),
    }
}

fn bad_suffix(
    text: &str,
    start: usize,
    cursor: usize,
    end: usize,
    word: &str,
    has_fraction: bool,
) -> Scanned {
    let rejection = if has_fraction {
        Rejection::broken(
            lexical::number::SUFFIX,
            start,
            end,
            format!(
                "the number `{}` ends in `{word}`, which isn't a type suffix: use `i`, `f` or `d`",
                &text[start..cursor]
            ),
        )
    } else {
        Rejection::broken(
            lexical::name::DIGITS,
            start,
            end,
            format!(
                "`{}` starts with a digit, so it isn't a name",
                &text[start..end]
            ),
        )
    };
    rejected(end, rejection)
}

fn exponent_end(bytes: &[u8], cursor: usize) -> Option<usize> {
    if !matches!(bytes.get(cursor), Some(b'e' | b'E')) {
        return None;
    }
    let digits_from = match bytes.get(cursor + 1) {
        Some(b'+' | b'-') => cursor + 2,
        _ => cursor + 1,
    };
    if bytes.get(digits_from).is_some_and(u8::is_ascii_digit) {
        Some(skip_while(bytes, digits_from, |byte| byte.is_ascii_digit()))
    } else {
        None
    }
}

fn detached_suffix(text: &str, cursor: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let probe = skip_while(bytes, cursor, |byte| {
        matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
    });
    let is_lone_suffix =
        matches!(bytes.get(probe), Some(b'i' | b'f' | b'd')) && !word_byte_at(text, probe + 1);
    (probe > cursor && is_lone_suffix).then_some(probe)
}

fn missing_suffix(text: &str, start: usize, cursor: usize) -> Scanned {
    let literal = &text[start..cursor];
    match detached_suffix(text, cursor) {
        Some(suffix_at) => rejected(
            suffix_at + 1,
            Rejection::broken(
                lexical::number::NO_SPACE,
                start,
                suffix_at + 1,
                format!(
                    "the suffix of `{literal}` must follow the last digit with no whitespace between them"
                ),
            ),
        ),
        None => rejected(
            cursor,
            Rejection::broken(
                lexical::number::SUFFIX,
                start,
                cursor,
                format!("the number `{literal}` has no type suffix: end it with `i`, `f` or `d`"),
            ),
        ),
    }
}

fn number_outcome(
    literal: &str,
    integer_text: &str,
    fraction_text: Option<&str>,
    exponent: Option<&str>,
    suffix: u8,
    start: usize,
    end: usize,
) -> Result<TokenKind, Rejection> {
    let integer_end = start + integer_text.len();
    if let Some(exponent) = exponent {
        if exponent.starts_with('E') {
            return Err(Rejection::broken(
                lexical::number::EXPONENT,
                start,
                end,
                format!("the exponent of `{literal}` is written with a lower-case `e`"),
            ));
        }
        if suffix != b'f' {
            return Err(Rejection::broken(
                lexical::number::EXPONENT,
                start,
                end,
                format!(
                    "`{literal}` has an exponent, and only a Float literal can have one: write it with `f`"
                ),
            ));
        }
    }
    match (suffix, fraction_text) {
        (b'i', Some(_)) => {
            return Err(Rejection::broken(
                types::literal::int::FRACTION,
                start,
                end,
                format!(
                    "the Int literal `{literal}` has a fractional part: write it with `f` or `d`"
                ),
            ));
        }
        (b'f' | b'd', None) => {
            return Err(Rejection::broken(
                lexical::number::FRACTION_FORM,
                start,
                end,
                format!("`{literal}` has no fraction: write at least one digit after a point"),
            ));
        }
        _ => {}
    }
    if !is_grouped(integer_text) {
        return Err(Rejection::broken(
            lexical::number::GROUPING,
            start,
            integer_end,
            format!(
                "the integer part `{integer_text}` of `{literal}` isn't grouped in threes with `_` from the right; three digits or fewer take no `_`"
            ),
        ));
    }
    if fraction_text.is_some_and(|fraction| fraction.contains('_')) {
        return Err(Rejection::broken(
            lexical::number::FRACTION_GROUPING,
            integer_end + 1,
            end - 1,
            format!(
                "the fraction of `{literal}` is grouped with `_`: only the integer part is grouped"
            ),
        ));
    }
    let integer_digits = integer_text.replace('_', "");
    if integer_digits.len() > 1 && integer_digits.starts_with('0') {
        return Err(Rejection::broken(
            lexical::number::LEADING_ZERO,
            start,
            integer_end,
            format!(
                "the integer part of `{literal}` starts with a zero: write `{}`",
                integer_digits.trim_start_matches('0')
            ),
        ));
    }
    let out_of_range =
        |message: String| Rejection::broken(lexical::number::RANGE, start, end, message);
    match (suffix, fraction_text) {
        (b'i', _) => int_magnitude(&integer_digits)
            .map(|magnitude| TokenKind::Int { magnitude })
            .ok_or_else(|| {
                out_of_range(format!(
                    "the Int literal `{literal}` is outside the 64-bit signed range"
                ))
            }),
        (b'f', Some(fraction)) => float_value(&integer_digits, fraction, exponent.unwrap_or(""))
            .map(|value| TokenKind::Float { value })
            .ok_or_else(|| {
                out_of_range(format!(
                    "the Float literal `{literal}` is too large for a binary64 number"
                ))
            }),
        (_, fraction) => decimal_value(&integer_digits, fraction.unwrap_or(""))
            .map(TokenKind::Decimal)
            .ok_or_else(|| {
                out_of_range(format!(
                    "the Decimal literal `{literal}` has more than {MAX_DECIMAL_DIGITS} significant digits"
                ))
            }),
    }
}
