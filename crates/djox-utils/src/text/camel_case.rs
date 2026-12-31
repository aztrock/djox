//! `"CamelCase"` to `"camel case"`: Django's `camel_case_to_spaces()`.

use crate::python_text::is_python_space;

/// Splits the words of a `CamelCase` name, strips and lowercases it.
pub fn camel_case_to_spaces(value: &str) -> String {
    let spaced = space_before_capitals(value);
    spaced.trim_matches(is_python_space).to_lowercase()
}

/// The first step: a space before each capital (`A` to `Z`) that starts a word.
pub fn space_before_capitals(value: &str) -> String {
    // Django's pattern is `((?<=[a-z])[A-Z])|([A-Z](?![A-Z]|$))`. It looks only
    // at ASCII letters, so looking at bytes is enough.
    let bytes = value.as_bytes();
    let mut spaced = String::with_capacity(value.len());
    for (position, character) in value.char_indices() {
        if character.is_ascii_uppercase() {
            let after_lowercase = position > 0 && bytes[position - 1].is_ascii_lowercase();
            // `get()` is `None` past the end, where Python would raise `IndexError`.
            let followed_by_other = match bytes.get(position + 1) {
                None => false,
                // Python's `$` also matches before a last newline.
                Some(b'\n') => position + 2 < bytes.len(),
                Some(next) => !next.is_ascii_uppercase(),
            };
            if after_lowercase || followed_by_other {
                spaced.push(' ');
            }
        }
        spaced.push(character);
    }
    spaced
}

#[cfg(test)]
mod tests {
    use super::*;

    // Django has no test in `test_text.py`; these are what `Options` relies on.
    #[test]
    fn words_of_a_class_name_are_split() {
        assert_eq!(camel_case_to_spaces("CamelCase"), "camel case");
        assert_eq!(camel_case_to_spaces("HTTPResponseCode"), "http response code");
        assert_eq!(camel_case_to_spaces("myABC"), "my abc");
        assert_eq!(camel_case_to_spaces(" Book "), "book");
        assert_eq!(camel_case_to_spaces("A\n"), "a");
    }

    #[test]
    fn a_last_capital_after_a_capital_stays_in_its_word() {
        assert_eq!(space_before_capitals("AB"), "AB");
        assert_eq!(space_before_capitals("AB\n"), "AB\n");
        assert_eq!(space_before_capitals("AB\n\n"), "A B\n\n");
    }
}
