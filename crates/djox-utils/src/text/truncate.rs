//! Cutting plain text after some characters or words: the plain text half of
//! Django's `Truncator`.
//!
//! A "character" here is what a reader sees: an accent written apart from its
//! letter (a "combining" character) doesn't count, and isn't cut from it.

use crate::python_text::is_python_space;

/// Django's `add_truncation_text()`: `marker` (such as `"…"`) after `text`, or
/// `text` put where `marker` says `%(truncated_text)s`. Other `%` codes are
/// Python's formatting, which isn't here.
pub fn add_truncation_text(text: &str, marker: &str) -> String {
    if marker.contains("%(truncated_text)s") {
        return marker.replace("%(truncated_text)s", text);
    }
    if text.ends_with(marker) {
        return text.to_string();
    }
    format!("{text}{marker}")
}

/// What `truncate_chars()` keeps of a text longer than `length` characters,
/// leaving room for `marker_text`. `None` if the whole text fits.
///
/// `text` must be in Unicode's NFC form, as Django makes it first.
pub fn kept_chars<'a>(
    text: &'a str,
    length: usize,
    marker_text: &str,
    is_combining: impl Fn(char) -> bool,
) -> Option<&'a str> {
    // How many characters can stay once the marker takes its room.
    let mut room = length;
    for character in marker_text.chars() {
        if room == 0 {
            break;
        }
        if !is_combining(character) {
            room -= 1;
        }
    }

    let mut characters_seen = 0;
    let mut cut_position = 0;
    for (position, character) in text.char_indices() {
        if is_combining(character) {
            continue;
        }
        // This character is the first that doesn't fit beside the marker.
        if characters_seen == room {
            cut_position = position;
        }
        characters_seen += 1;
        if characters_seen > length {
            return Some(&text[..cut_position]);
        }
    }
    None
}

/// `Truncator(text).chars(length, marker)`, for a `text` already in NFC.
pub fn truncate_chars(text: &str, length: usize, marker: &str, is_combining: impl Fn(char) -> bool) -> String {
    if length == 0 {
        return String::new();
    }
    let marker_text = add_truncation_text("", marker);
    match kept_chars(text, length, &marker_text, is_combining) {
        Some(kept) => add_truncation_text(kept, marker),
        None => text.to_string(),
    }
}

/// The first `length` words of `text`, one space between them, and whether
/// words were left out.
pub fn first_words(text: &str, length: usize) -> (String, bool) {
    let mut joined = String::new();
    // Python's `split()`: runs of spaces separate words. `|word|` starts a
    // closure, like a `lambda`.
    let words = text.split(is_python_space).filter(|word| !word.is_empty());
    for (number, word) in words.enumerate() {
        if number == length {
            return (joined, true);
        }
        if number > 0 {
            joined.push(' ');
        }
        joined.push_str(word);
    }
    (joined, false)
}

/// `Truncator(text).words(length, marker)`.
pub fn truncate_words(text: &str, length: usize, marker: &str) -> String {
    if length == 0 {
        return String::new();
    }
    let (words, was_cut) = first_words(text, length);
    if was_cut {
        add_truncation_text(&words, marker)
    } else {
        words
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Enough of `unicodedata.combining()` for these tests.
    fn is_combining(character: char) -> bool {
        ('\u{300}'..'\u{370}').contains(&character)
    }

    fn chars(text: &str, length: usize, marker: &str) -> String {
        truncate_chars(text, length, marker, is_combining)
    }

    // utils_tests.test_text.TestUtilsText.test_truncate_chars (the NFD text is
    // normalized by Python, so only the NFC one is here)
    #[test]
    fn django_test_truncate_chars() {
        let text = "The quick brown fox jumped over the lazy dog.";
        assert_eq!(chars(text, 100, "…"), text);
        assert_eq!(chars(text, 21, "…"), "The quick brown fox …");
        assert_eq!(chars(text, 23, "....."), "The quick brown fo.....");
        assert_eq!(chars(text, 4, "....."), ".....");

        assert_eq!(chars("oüoüoüoü", 8, "…"), "oüoüoüoü");
        assert_eq!(chars("oüoüoüoü", 3, "…"), "oü…");

        let text = "-B\u{30a}B\u{30a}----8";
        assert_eq!(chars(text, 3, "…"), "-B\u{30a}…");
        assert_eq!(chars(text, 5, "…"), "-B\u{30a}B\u{30a}-…");
        assert_eq!(chars(text, 8, "…"), text);

        assert_eq!(chars("-----", 4, "B\u{30a}"), "---B\u{30a}");
        assert_eq!(chars("-----", 5, "B\u{30a}"), "-----");

        assert_eq!(chars("asdf", 1, "..."), "...");
        assert_eq!(chars("The quick brown fox", 10, "…"), "The quick…");
    }

    // utils_tests.test_text.TestUtilsText.test_truncate_words
    #[test]
    fn django_test_truncate_words() {
        let text = "The quick brown fox jumped over the lazy dog.";
        assert_eq!(truncate_words(text, 10, "…"), text);
        assert_eq!(truncate_words(text, 4, "…"), "The quick brown fox…");
        assert_eq!(truncate_words(text, 4, "[snip]"), "The quick brown fox[snip]");
        assert_eq!(truncate_words(text, 0, ""), "");
    }

    #[test]
    fn a_marker_can_say_where_the_text_goes() {
        assert_eq!(add_truncation_text("ab", "[%(truncated_text)s]"), "[ab]");
        assert_eq!(add_truncation_text("ab…", "…"), "ab…");
    }
}
