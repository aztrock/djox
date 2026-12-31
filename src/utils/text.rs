//! `djox.utils.text`, for Python.
//!
//! The arguments are plain texts: `src/djox/utils/text.py` does what is about
//! Django (lazy texts, exceptions, translations) and the steps that depend on
//! Python's Unicode version (`lower()`, `upper()`, normalizing). A text with
//! half a character (a "surrogate") raises `UnicodeEncodeError` here.

use djox_utils::text;
use pyo3::prelude::*;

use super::python_characters::{is_python_combining_character, is_python_word_character};

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(capfirst, module)?)?;
    module.add_function(wrap_pyfunction!(normalize_newlines, module)?)?;
    module.add_function(wrap_pyfunction!(letters_to_digits, module)?)?;
    module.add_function(wrap_pyfunction!(space_before_capitals, module)?)?;
    module.add_function(wrap_pyfunction!(wrap, module)?)?;
    module.add_function(wrap_pyfunction!(get_valid_filename, module)?)?;
    module.add_function(wrap_pyfunction!(slugify, module)?)?;
    module.add_function(wrap_pyfunction!(smart_split, module)?)?;
    module.add_function(wrap_pyfunction!(unescape_string_literal, module)?)?;
    module.add_function(wrap_pyfunction!(kept_chars, module)?)?;
    module.add_function(wrap_pyfunction!(first_words, module)?)?;
    Ok(())
}

/// The first letter in upper case. Python calls this for ASCII first letters.
#[pyfunction]
fn capfirst(text: &str) -> String {
    text::capfirst(text)
}

/// `\r\n` and `\r` as `\n`.
#[pyfunction]
fn normalize_newlines(text: &str) -> String {
    text::normalize_newlines(text)
}

/// The letters of a lowercase phone number as digits.
#[pyfunction]
fn letters_to_digits(lowercase_phone: &str) -> String {
    text::letters_to_digits(lowercase_phone)
}

/// A space before each capital that starts a word.
#[pyfunction]
fn space_before_capitals(value: &str) -> String {
    text::space_before_capitals(value)
}

/// Long lines broken between words.
#[pyfunction]
fn wrap(text: &str, width: usize) -> String {
    text::wrap(text, width)
}

/// A safe file name, or `None` if nothing usable is left.
#[pyfunction]
fn get_valid_filename(py: Python<'_>, name: &str) -> Option<String> {
    // `|character|` starts a closure, like a `lambda`.
    text::get_valid_filename(name, |character| is_python_word_character(py, character))
}

/// The last steps of `slugify()`, on a normalized, lowercase text.
#[pyfunction]
fn slugify(py: Python<'_>, normalized_text: &str) -> String {
    text::slugify(normalized_text, |character| is_python_word_character(py, character))
}

/// The words of a text, quoted phrases whole.
#[pyfunction]
fn smart_split(text: &str) -> Vec<&str> {
    text::smart_split(text)
}

/// The text of a quoted string, or `None` if it isn't one.
#[pyfunction]
fn unescape_string_literal(literal: &str) -> Option<String> {
    text::unescape_string_literal(literal)
}

/// The part of a too long text to keep, or `None` if it all fits.
/// `'a` says the answer is a slice of `text`, alive as long as it.
#[pyfunction]
fn kept_chars<'a>(py: Python<'_>, text: &'a str, length: usize, marker_text: &str) -> Option<&'a str> {
    text::kept_chars(text, length, marker_text, |character| {
        is_python_combining_character(py, character)
    })
}

/// The first words of a text, and whether words were left out.
#[pyfunction]
fn first_words(text: &str, length: usize) -> (String, bool) {
    text::first_words(text, length)
}
