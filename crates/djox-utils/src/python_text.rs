//! What Python's `str` methods call a space and a line end. Rust's own rules
//! differ a little, and `djox.utils` must answer like Python.

/// Python's `str.isspace()`, which `str.split()`, `str.strip()` and the `\s`
/// of Python's regular expressions use too.
pub(crate) fn is_python_space(character: char) -> bool {
    // Rust's `is_whitespace()` is Unicode's list; Python adds the four
    // "information separators" (28 to 31). `matches!` is a `match` giving a `bool`.
    character.is_whitespace() || matches!(character, '\x1c'..='\x1f')
}

/// Python's `str.splitlines()`: the lines of `text`, without their line ends.
pub(crate) fn split_python_lines(text: &str) -> Vec<&str> {
    // `&str` in the result: each line is a borrowed slice of `text`, not a copy.
    let mut lines = Vec::new();
    let mut line_start = 0;
    let mut characters = text.char_indices().peekable();
    // `while let` runs as long as there is a next item (not `None`).
    while let Some((position, character)) = characters.next() {
        let ends_line = matches!(
            character,
            '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
        );
        if !ends_line {
            continue;
        }
        lines.push(&text[line_start..position]);
        line_start = position + character.len_utf8();
        // `\r\n` is one line end.
        if character == '\r' && matches!(characters.peek(), Some((_, '\n'))) {
            characters.next();
            line_start += 1;
        }
    }
    if line_start < text.len() {
        lines.push(&text[line_start..]);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_counts_four_separator_characters_as_spaces() {
        for character in [' ', '\t', '\n', '\x1c', '\x1f', '\u{85}', '\u{a0}', '\u{3000}'] {
            assert!(is_python_space(character), "{character:?}");
        }
        for character in ['a', '\x08', '\u{180e}', '\u{200b}'] {
            assert!(!is_python_space(character), "{character:?}");
        }
    }

    #[test]
    fn lines_end_where_python_ends_them() {
        assert_eq!(
            split_python_lines("a\nb\r\nc\rd\x0ce\u{2028}f\n"),
            ["a", "b", "c", "d", "e", "f"]
        );
        assert_eq!(split_python_lines("\n\nx\x1fy"), ["", "", "x\x1fy"]);
        assert!(split_python_lines("").is_empty());
    }
}
