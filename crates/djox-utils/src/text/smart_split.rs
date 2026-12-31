//! Splitting at spaces, keeping quoted phrases whole: Django's `smart_split()`,
//! used to read template tags.

use std::sync::LazyLock;

use regex::Regex;

/// Django's `smart_split_re`: a run of characters with at least one whole quoted
/// phrase in it, or else a run without spaces. `LazyLock` builds the pattern the
/// first time it is used and keeps it.
static WORD: LazyLock<Regex> = LazyLock::new(|| {
    // Python's `\s`, written out (see `python_text.rs`).
    let space = r"\t-\r\x1c-\x20\x85\xa0\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}";
    // Characters outside quotes, and a quoted phrase with `\` escapes.
    let plain = format!(r#"[^{space}'"]*"#);
    let quoted = r#"(?:"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')"#;
    let pattern = format!(r"{plain}(?:{quoted}{plain})+|[^{space}]+");
    // `expect` stops the program on an error, which a fixed pattern can't give.
    Regex::new(&pattern).expect("the pattern is valid")
});

/// The words of `text`. A quoted phrase stays in one word, quotes included.
pub fn smart_split(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    for found in WORD.find_iter(text) {
        words.push(found.as_str());
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_text.TestUtilsText.test_smart_split
    #[test]
    fn django_test_smart_split() {
        let items: [(&str, &[&str]); 12] = [
            (r#"This is "a person" test."#, &["This", "is", r#""a person""#, "test."]),
            (
                r#"This is "a person's" test."#,
                &["This", "is", r#""a person's""#, "test."],
            ),
            (
                r#"This is "a person\"s" test."#,
                &["This", "is", r#""a person\"s""#, "test."],
            ),
            (r#""a 'one"#, &[r#""a"#, "'one"]),
            ("all friends' tests", &["all", "friends'", "tests"]),
            (
                r#"url search_page words="something else""#,
                &["url", "search_page", r#"words="something else""#],
            ),
            (
                "url search_page words='something else'",
                &["url", "search_page", "words='something else'"],
            ),
            (
                r#"url search_page words "something else""#,
                &["url", "search_page", "words", r#""something else""#],
            ),
            (
                r#"url search_page words-"something else""#,
                &["url", "search_page", r#"words-"something else""#],
            ),
            ("url search_page words=hello", &["url", "search_page", "words=hello"]),
            (
                r#"url search_page words="something else"#,
                &["url", "search_page", r#"words="something"#, "else"],
            ),
            ("cut:','|cut:' '", &["cut:','|cut:' '"]),
        ];
        for (value, expected) in items {
            assert_eq!(smart_split(value), expected);
        }
    }

    #[test]
    fn python_spaces_separate_words() {
        assert_eq!(smart_split("a\x1cb\u{a0}c\u{3000}d"), ["a", "b", "c", "d"]);
    }
}
