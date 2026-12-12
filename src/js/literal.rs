use std::fmt::Write as _;

const SAFE_INTEGER_LIMIT: i128 = 9_007_199_254_740_991;

pub fn text_literal(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for character in text.chars() {
        match character {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            control if control.is_control() || control == '\u{2028}' || control == '\u{2029}' => {
                let _ = write!(literal, "\\u{:04x}", character as u32);
            }
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

pub fn template_literal(text: &str) -> String {
    let mut literal = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' => literal.push_str("\\\\"),
            '`' => literal.push_str("\\`"),
            '$' => literal.push_str("\\$"),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            control if control.is_control() || control == '\u{2028}' || control == '\u{2029}' => {
                let _ = write!(literal, "\\u{:04x}", character as u32);
            }
            other => literal.push(other),
        }
    }
    literal
}

pub fn int_literal(text: &str) -> String {
    match text.parse::<i128>() {
        Ok(value) if value.unsigned_abs() <= SAFE_INTEGER_LIMIT as u128 => text.to_string(),
        _ => format!("{text}n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_literals_escape_quotes_backslashes_and_newlines() {
        assert_eq!(text_literal("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }

    #[test]
    fn text_literals_escape_control_and_separator_characters() {
        assert_eq!(text_literal("\u{1}\u{2028}"), "\"\\u0001\\u2028\"");
    }

    #[test]
    fn text_literals_keep_braces_and_non_ascii_text() {
        assert_eq!(text_literal("{é}"), "\"{é}\"");
    }

    #[test]
    fn template_literals_escape_backticks_and_dollars() {
        assert_eq!(template_literal("a`b${c}"), "a\\`b\\${c}");
    }

    #[test]
    fn int_literals_are_numbers_while_safe_and_bigints_beyond() {
        assert_eq!(int_literal("42"), "42");
        assert_eq!(int_literal("-9007199254740991"), "-9007199254740991");
        assert_eq!(int_literal("9007199254740992"), "9007199254740992n");
        assert_eq!(
            int_literal("123456789012345678901234"),
            "123456789012345678901234n"
        );
    }
}
