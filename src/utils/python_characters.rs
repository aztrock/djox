//! Questions about one character that depend on the Unicode version. Rust's
//! version and Python's differ, so the running Python answers.

use pyo3::intern;
use pyo3::prelude::*;
use pyo3::types::PyString;

/// Python's `\w`: a letter or a number of any script, or `_`.
pub(crate) fn is_python_word_character(py: Python<'_>, character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_alphanumeric() || character == '_';
    }
    let text = PyString::new(py, &character.to_string());
    let answer = text.call_method0(intern!(py, "isalnum"));
    answer.and_then(|answer| answer.extract()).unwrap_or(false)
}

/// Whether `unicodedata.combining()` is not 0: an accent that goes on the letter
/// before it.
pub(crate) fn is_python_combining_character(py: Python<'_>, character: char) -> bool {
    // The first one is U+0300, in every version: no need to ask about Latin text.
    if character < '\u{300}' {
        return false;
    }
    let unicodedata = py.import(intern!(py, "unicodedata"));
    let answer = unicodedata.and_then(|module| module.call_method1(intern!(py, "combining"), (character,)));
    answer
        .and_then(|class| class.extract::<u8>())
        .is_ok_and(|class| class != 0)
}
