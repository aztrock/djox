//! Newlines of every system as `\n`: Django's `normalize_newlines()`.

/// `\r\n` and `\r` written as `\n`.
pub fn normalize_newlines(text: &str) -> String {
    // `\r\n` first, so it doesn't become two newlines.
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_text.TestUtilsText.test_normalize_newlines
    #[test]
    fn django_test_normalize_newlines() {
        assert_eq!(normalize_newlines("abc\ndef\rghi\r\n"), "abc\ndef\nghi\n");
        assert_eq!(normalize_newlines("\n\r\r\n\r"), "\n\n\n\n");
        assert_eq!(normalize_newlines("abcdefghi"), "abcdefghi");
        assert_eq!(normalize_newlines(""), "");
    }
}
