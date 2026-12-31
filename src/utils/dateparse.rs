//! `djox.utils.dateparse`, for Python.

use pyo3::prelude::*;
use pyo3::types::{PyDelta, PyString};

use super::duration::{duration_to_python, python_error};

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(parse_duration, module)?)?;
    Ok(())
}

/// Text to `timedelta`, or `None` if it isn't a duration.
#[pyfunction]
fn parse_duration<'py>(value: &Bound<'py, PyString>) -> PyResult<Option<Bound<'py, PyDelta>>> {
    // A Python `str` can hold half characters (surrogates) that Rust's text
    // can't. "Lossy" replaces them; no duration has any, so the answer is the same.
    let text = value.to_string_lossy();
    match djox_utils::dateparse::parse_duration(&text).map_err(python_error)? {
        Some(duration) => Ok(Some(duration_to_python(value.py(), duration)?)),
        None => Ok(None),
    }
}
