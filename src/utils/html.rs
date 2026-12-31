//! `djox.utils.html`, for Python.
//!
//! The arguments are plain texts: `src/djox/utils/html.py` does what is about
//! Django (lazy texts, `SafeString`). A text with half a character (a
//! "surrogate") raises `UnicodeEncodeError` here, as Rust text can't hold it,
//! and the Python module then asks Django.

use djox_utils::html;
use pyo3::prelude::*;

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(escape, module)?)?;
    module.add_function(wrap_pyfunction!(escapejs, module)?)?;
    module.add_function(wrap_pyfunction!(linebreaks, module)?)?;
    module.add_function(wrap_pyfunction!(avoid_wrapping, module)?)?;
    module.add_function(wrap_pyfunction!(strip_spaces_between_tags, module)?)?;
    Ok(())
}

/// `&`, `<`, `>`, `"` and `'` as HTML entities.
#[pyfunction]
fn escape(text: &str) -> String {
    html::escape(text)
}

/// A text for inside a JavaScript string.
#[pyfunction]
fn escapejs(value: &str, high_control_characters: bool) -> String {
    html::escapejs(value, high_control_characters)
}

/// Newlines as `<p>` and `<br>`.
#[pyfunction]
fn linebreaks(value: &str, autoescape: bool) -> String {
    html::linebreaks(value, autoescape)
}

/// Spaces as non-breaking spaces.
#[pyfunction]
fn avoid_wrapping(value: &str) -> String {
    html::avoid_wrapping(value)
}

/// Removes the spaces between two tags.
#[pyfunction]
fn strip_spaces_between_tags(value: &str) -> String {
    html::strip_spaces_between_tags(value)
}
