pub enum Case {
    Snake,
    Pascal,
}

pub fn violation(kind: &str, name: &str, case: Case) -> Option<String> {
    let (valid, label) = match case {
        Case::Snake => (is_snake_case(name), "snake_case"),
        Case::Pascal => (is_pascal_case(name), "PascalCase"),
    };
    (!valid).then(|| format!("{kind} `{name}` must be {label}"))
}

fn is_snake_case(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_lowercase())
        && name.split('_').all(|segment| {
            !segment.is_empty()
                && segment
                    .chars()
                    .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit())
        })
}

fn is_pascal_case(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase())
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_snake_case_names() {
        for name in ["x", "say_hello", "by_three", "value2", "a1_b2"] {
            assert!(is_snake_case(name), "{name}");
        }
    }

    #[test]
    fn rejects_other_snake_case_shapes() {
        for name in ["sayHello", "Say", "_x", "x_", "a__b", "", "2x", "a-b"] {
            assert!(!is_snake_case(name), "{name}");
        }
    }

    #[test]
    fn accepts_and_rejects_pascal_case_names() {
        for name in ["Point", "ApiError", "A1"] {
            assert!(is_pascal_case(name), "{name}");
        }
        for name in ["point", "Api_Error", "", "_A"] {
            assert!(!is_pascal_case(name), "{name}");
        }
    }

    #[test]
    fn violation_names_kind_and_case() {
        assert_eq!(
            violation("function", "sayHello", Case::Snake).unwrap(),
            "function `sayHello` must be snake_case"
        );
        assert_eq!(violation("type", "Point", Case::Pascal), None);
    }
}
