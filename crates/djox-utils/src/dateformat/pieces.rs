//! Splitting a format string: which characters are specifiers (`Y`, `m`...)
//! and which are text to copy.

/// The characters that stand for a part of a date or time.
const SPECIFIERS: &str = "aAbcdDeEfFgGhHiIjlLmMnNoOPrsStTUuwWyYzZ";

/// One part of a format string. An `enum` whose cases carry a value: each
/// `Piece` is either some text or one specifier.
#[derive(Debug, Clone, PartialEq)] // written for us: a debug print, `.clone()` and `==`
pub enum Piece {
    /// Copied as it is (the backslashes already taken out).
    Text(String),
    /// Replaced by a part of the date or time.
    Specifier(char),
}

/// `format_string` as pieces. A specifier right after a backslash is text.
pub fn split_format(format_string: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    // The text since the last specifier, backslashes included.
    let mut text = String::new();
    let mut previous = None;
    for character in format_string.chars() {
        if SPECIFIERS.contains(character) && previous != Some('\\') {
            if !text.is_empty() {
                pieces.push(Piece::Text(remove_backslashes(&text)));
                text.clear();
            }
            pieces.push(Piece::Specifier(character));
        } else {
            text.push(character);
        }
        previous = Some(character);
    }
    if !text.is_empty() {
        pieces.push(Piece::Text(remove_backslashes(&text)));
    }
    pieces
}

/// Django's `re.sub(r"\\(.)", r"\1", text)`: each backslash goes and the
/// character after it stays. A `.` doesn't match a line end, so a backslash
/// before one (or at the very end) stays.
fn remove_backslashes(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    // `peekable()` lets us look at the next character without taking it.
    let mut characters = text.chars().peekable();
    // `while let` runs as long as there is a next item (not `None`).
    while let Some(character) = characters.next() {
        if character == '\\'
            && let Some(next) = characters.next_if(|&next| next != '\n')
        {
            result.push(next);
        } else {
            result.push(character);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Piece {
        Piece::Text(text.to_string())
    }

    #[test]
    fn a_format_is_split_into_texts_and_specifiers() {
        assert_eq!(
            split_format("j. N"),
            [Piece::Specifier('j'), text(". "), Piece::Specifier('N')]
        );
        assert!(split_format("").is_empty());
    }

    #[test]
    fn a_backslash_makes_the_next_character_plain_text() {
        assert_eq!(split_format(r"\Y\\"), [text(r"Y\")]);
        // As in Django, the letter after two backslashes is not a specifier either.
        assert_eq!(split_format(r"\\Y"), [text(r"\Y")]);
        // A backslash before a line end, or at the very end, stays.
        assert_eq!(split_format("\\\n\\"), [text("\\\n\\")]);
    }
}
