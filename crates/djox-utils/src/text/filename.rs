//! A text made into a safe file name: Django's `get_valid_filename()`.

use crate::python_text::is_python_space;

/// Keeps letters, numbers, `-`, `_` and `.`, with spaces turned into `_`.
/// `None` when nothing usable is left (Django raises `SuspiciousFileOperation`).
pub fn get_valid_filename(name: &str, is_word_character: impl Fn(char) -> bool) -> Option<String> {
    let spaced = name.trim_matches(is_python_space).replace(' ', "_");
    let mut filename = String::with_capacity(spaced.len());
    for character in spaced.chars() {
        if character == '-' || character == '.' || is_word_character(character) {
            filename.push(character);
        }
    }
    // These name no file, or a folder.
    if matches!(filename.as_str(), "" | "." | "..") {
        return None;
    }
    Some(filename)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_filename(name: &str) -> Option<String> {
        get_valid_filename(name, |character| character.is_alphanumeric() || character == '_')
    }

    // utils_tests.test_text.TestUtilsText.test_get_valid_filename
    #[test]
    fn django_test_get_valid_filename() {
        let filename = "^&'@{}[],$=!-#()%+~_123.txt";
        assert_eq!(valid_filename(filename).unwrap(), "-_123.txt");
        assert_eq!(valid_filename("???"), None);
        assert_eq!(valid_filename("$.$.$"), None);
        assert_eq!(
            valid_filename("john's portrait in 2004.jpg").unwrap(),
            "johns_portrait_in_2004.jpg"
        );
    }
}
