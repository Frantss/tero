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
                let mut units = [0u16; 2];
                for unit in control.encode_utf16(&mut units) {
                    literal.push_str(&format!("\\u{unit:04x}"));
                }
            }
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_quotes_backslashes_and_newlines() {
        assert_eq!(text_literal("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }

    #[test]
    fn escapes_control_and_line_separator_characters() {
        assert_eq!(text_literal("\u{1}\u{2028}"), "\"\\u0001\\u2028\"");
    }

    #[test]
    fn keeps_braces_and_non_ascii_text() {
        assert_eq!(text_literal("{é}"), "\"{é}\"");
    }
}
