//! A quoted string to its text: Django's `unescape_string_literal()`.

/// `"a \"b\""` (quotes included) to `a "b"`. `None` if `literal` doesn't start
/// and end with the same quote (Django raises `ValueError`).
pub fn unescape_string_literal(literal: &str) -> Option<String> {
    let quote = literal.chars().next()?; // `?`: return `None` for an empty text
    if !matches!(quote, '"' | '\'') || !literal.ends_with(quote) {
        return None;
    }
    // A lone quote is its own start and end: Python's `s[1:-1]` is then empty.
    let inside = if literal.len() == 1 {
        ""
    } else {
        &literal[1..literal.len() - 1]
    };
    let unescaped_quotes = inside.replace(&format!("\\{quote}"), &quote.to_string());
    Some(unescaped_quotes.replace(r"\\", r"\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_text.TestUtilsText.test_unescape_string_literal
    #[test]
    fn django_test_unescape_string_literal() {
        let items = [
            (r#""abc""#, "abc"),
            ("'abc'", "abc"),
            (r#""a \"bc\"""#, r#"a "bc""#),
            (r"'\'ab\' c'", "'ab' c"),
        ];
        for (value, output) in items {
            assert_eq!(unescape_string_literal(value).unwrap(), output);
        }
    }

    // utils_tests.test_text.TestUtilsText.test_unescape_string_literal_invalid_value
    #[test]
    fn django_test_unescape_string_literal_invalid_value() {
        for item in ["", "abc", "'abc\""] {
            assert_eq!(unescape_string_literal(item), None);
        }
    }
}
