//! `djox.utils.numberformat`, for Python.
//!
//! `src/djox/utils/numberformat.py` reads Django's settings and turns the
//! number into text; this writes it with its separators.

use djox_utils::numberformat::{self, NumberFormat};
use pyo3::prelude::*;

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(format_number, module)?)?;
    Ok(())
}

/// A number (as text) with its separators, or `None` for a text that isn't one.
/// `Vec` is a `list`; `Option<usize>` is a positive `int` or `None`.
#[pyfunction]
fn format_number(
    number_text: &str,
    decimal_separator: &str,
    decimal_positions: Option<usize>,
    grouping: Vec<usize>,
    thousand_separator: &str,
) -> Option<String> {
    let format = NumberFormat {
        decimal_separator,
        decimal_positions,
        grouping: &grouping,
        thousand_separator,
    };
    numberformat::format_number(number_text, &format)
}
