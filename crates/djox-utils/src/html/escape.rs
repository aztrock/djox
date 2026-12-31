//! Text made safe to put in HTML: Python's `html.escape()`, which is what
//! Django's `escape()` calls.

/// `&`, `<`, `>`, `"` and `'` written as HTML entities.
pub fn escape(text: &str) -> String {
    // `with_capacity` reserves the memory once; most texts have little to escape.
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_html.TestUtilsHtml.test_escape
    #[test]
    fn django_test_escape() {
        let items = [
            ("&", "&amp;"),
            ("<", "&lt;"),
            (">", "&gt;"),
            ("\"", "&quot;"),
            ("'", "&#x27;"),
        ];
        for (value, output) in items {
            assert_eq!(escape(value), output);
            assert_eq!(escape(&format!("asdf{value}fdsa")), format!("asdf{output}fdsa"));
            assert_eq!(escape(&format!("{value}1")), format!("{output}1"));
            assert_eq!(escape(&format!("1{value}b")), format!("1{output}b"));
            assert_eq!(escape(&value.repeat(2)), output.repeat(2));
        }
        assert_eq!(escape("<&"), "&lt;&amp;");
    }
}
