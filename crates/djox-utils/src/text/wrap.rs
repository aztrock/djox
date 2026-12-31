//! Breaking long lines between words: Django's `wrap()`.

use crate::python_text::{is_python_space, split_python_lines};

/// Breaks the lines of `text` so each has at most `width` characters, without
/// cutting words. The line breaks `text` had already stay.
pub fn wrap(text: &str, width: usize) -> String {
    let mut wrapped = Vec::new();
    for line in split_python_lines(text) {
        let pieces = wrap_line(&expand_tabs(line), width);
        if pieces.is_empty() {
            // A line of only spaces: keep it as it was.
            wrapped.push(line.to_string());
        } else {
            wrapped.extend(pieces);
        }
    }
    if text.ends_with('\n') {
        wrapped.push(String::new());
    }
    wrapped.join("\n")
}

/// Python's `str.expandtabs()`: each tab becomes the spaces up to the next
/// column that is a multiple of 8. `line` has no line ends.
fn expand_tabs(line: &str) -> String {
    let mut expanded = String::with_capacity(line.len());
    let mut column = 0;
    for character in line.chars() {
        if character == '\t' {
            let spaces = 8 - column % 8;
            for _ in 0..spaces {
                expanded.push(' ');
            }
            column += spaces;
        } else {
            expanded.push(character);
            column += 1;
        }
    }
    expanded
}

/// One line wrapped like Python's `textwrap.TextWrapper`, with the options
/// Django gives it. No pieces for a line of only spaces.
fn wrap_line(line: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    // `textwrap` builds lines from "chunks": runs of spaces and runs of other
    // characters. `start..end` below walks over them.
    let chunks = split_chunks(line);
    let mut start = 0;
    while start < chunks.len() {
        // Spaces where a line was broken are dropped, except before the first line.
        if is_blank(chunks[start]) && !lines.is_empty() {
            start += 1;
        }
        let mut end = start;
        let mut length = 0;
        while end < chunks.len() && length + chunks[end].chars().count() <= width {
            length += chunks[end].chars().count();
            end += 1;
        }
        // A word longer than a whole line gets a line of its own, uncut.
        if end == start && end < chunks.len() && chunks[end].chars().count() > width {
            end += 1;
        }
        let mut kept = &chunks[start..end];
        if let Some((last, before)) = kept.split_last()
            && is_blank(last)
        {
            kept = before;
        }
        if !kept.is_empty() {
            lines.push(kept.concat());
        }
        start = end;
    }
    lines
}

/// `"a  b"` to `["a", "  ", "b"]`. Only the plain space is left to split at:
/// tabs are expanded, and the other ASCII spaces end lines.
fn split_chunks(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut chunks = Vec::new();
    let mut chunk_start = 0;
    for position in 1..=bytes.len() {
        let chunk_ends = position == bytes.len() || (bytes[position] == b' ') != (bytes[position - 1] == b' ');
        if chunk_ends {
            chunks.push(&line[chunk_start..position]);
            chunk_start = position;
        }
    }
    chunks
}

/// Python's `chunk.strip() == ""`: a non-breaking space counts as blank too.
fn is_blank(chunk: &str) -> bool {
    chunk.chars().all(is_python_space)
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_text.TestUtilsText.test_wrap
    #[test]
    fn django_test_wrap() {
        let digits = "1234 67 9";
        assert_eq!(wrap(digits, 100), "1234 67 9");
        assert_eq!(wrap(digits, 9), "1234 67 9");
        assert_eq!(wrap(digits, 8), "1234 67\n9");
        assert_eq!(wrap("short\na long line", 7), "short\na long\nline");
        assert_eq!(
            wrap("do-not-break-long-words please? ok", 8),
            "do-not-break-long-words\nplease?\nok"
        );
        let long_word = format!("l{}ng", "o".repeat(20));
        assert_eq!(wrap(&long_word, 20), long_word);
        assert_eq!(
            wrap(&format!("a {long_word} word"), 10),
            format!("a\n{long_word}\nword")
        );
    }

    // What Python's `textwrap` does with spaces and tabs.
    #[test]
    fn spaces_tabs_and_blank_lines_are_kept_like_textwrap() {
        assert_eq!(wrap("  a  \n   \n\tb\n", 10), "  a\n   \n        b\n");
        assert_eq!(wrap("ab\tc", 20), "ab      c");
    }
}
