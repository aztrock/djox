//! A text made into a part of a URL: the end of Django's `slugify()`.
//!
//! Django first normalizes the text (Unicode NFKD or NFKC) and lowercases it.
//! Both depend on the Unicode version, so `djox.utils` leaves those two steps
//! to Python and this file does the rest.

use crate::python_text::is_python_space;

/// Keeps letters, numbers, `_` and `-` of a normalized, lowercase text; turns
/// each run of spaces and `-` into one `-`; and removes `-` and `_` at the ends.
pub fn slugify(normalized_text: &str, is_word_character: impl Fn(char) -> bool) -> String {
    let mut slug = String::with_capacity(normalized_text.len());
    // Whether spaces or `-` came since the last character kept.
    let mut separator_pending = false;
    for character in normalized_text.chars() {
        if character == '-' || is_python_space(character) {
            separator_pending = true;
        } else if is_word_character(character) {
            if separator_pending {
                slug.push('-');
                separator_pending = false;
            }
            slug.push(character);
        }
        // Anything else is dropped.
    }
    // A separator still pending is at the end, where it would be removed anyway.
    slug.trim_matches(['-', '_']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slug(text: &str) -> String {
        slugify(text, |character| character.is_alphanumeric() || character == '_')
    }

    // utils_tests.test_text.TestUtilsText.test_slugify (the texts lowercased,
    // and the ones that need no Unicode normalization)
    #[test]
    fn django_test_slugify() {
        let items = [
            ("hello, world!", "hello-world"),
            ("spam & eggs", "spam-eggs"),
            (" multiple---dash and  space ", "multiple-dash-and-space"),
            ("\t whitespace-in-value \n", "whitespace-in-value"),
            ("underscore_in-value", "underscore_in-value"),
            ("__strip__underscore-value___", "strip__underscore-value"),
            ("--strip-dash-value---", "strip-dash-value"),
            ("__strip-mixed-value---", "strip-mixed-value"),
            ("_ -strip-mixed-value _-", "strip-mixed-value"),
            ("spam & ıçüş", "spam-ıçüş"),
            ("foo ıç bar", "foo-ıç-bar"),
            ("    foo ıç bar", "foo-ıç-bar"),
            ("你好", "你好"),
        ];
        for (value, output) in items {
            assert_eq!(slug(value), output);
        }
    }
}
