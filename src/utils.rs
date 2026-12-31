//! The functions of `djox.utils`: the `djox-utils` crate, for Python.
//!
//! Each function here only converts: Python's `timedelta` to a [`Duration`],
//! the crate does the work, and the answer goes back to Python.

use djox_utils::{Duration, Error};
use pyo3::exceptions::PyOverflowError;
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::types::{PyDelta, PyString};

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(duration_string, module)?)?;
    module.add_function(wrap_pyfunction!(duration_iso_string, module)?)?;
    module.add_function(wrap_pyfunction!(duration_microseconds, module)?)?;
    module.add_function(wrap_pyfunction!(parse_duration, module)?)?;
    Ok(())
}

/// `timedelta` to `"1 01:03:05.012345"`.
#[pyfunction]
fn duration_string(duration: &Bound<'_, PyDelta>) -> PyResult<String> {
    Ok(djox_utils::duration::duration_string(duration_from_python(duration)?))
}

/// `timedelta` to ISO 8601's `"P1DT01H03M05.012345S"`.
#[pyfunction]
fn duration_iso_string(duration: &Bound<'_, PyDelta>) -> PyResult<String> {
    djox_utils::duration::duration_iso_string(duration_from_python(duration)?).map_err(python_error)
}

/// `timedelta` to its number of microseconds.
#[pyfunction]
fn duration_microseconds(delta: &Bound<'_, PyDelta>) -> PyResult<i128> {
    Ok(djox_utils::duration::duration_microseconds(duration_from_python(
        delta,
    )?))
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

fn duration_from_python(delta: &Bound<'_, PyDelta>) -> PyResult<Duration> {
    let py = delta.py();
    // `intern!` makes the Python string of the name once and keeps it.
    Ok(Duration {
        days: delta.getattr(intern!(py, "days"))?.extract()?,
        seconds: delta.getattr(intern!(py, "seconds"))?.extract()?,
        microseconds: delta.getattr(intern!(py, "microseconds"))?.extract()?,
    })
}

fn duration_to_python(py: Python<'_>, duration: Duration) -> PyResult<Bound<'_, PyDelta>> {
    // A `Duration` is always within these sizes: `as` loses nothing.
    let days = duration.days as i32;
    let seconds = duration.seconds as i32;
    let microseconds = duration.microseconds as i32;
    PyDelta::new(py, days, seconds, microseconds, false)
}

/// The exception Python itself raises for the same problem.
fn python_error(error: Error) -> PyErr {
    match error {
        Error::DurationOutOfRange => PyOverflowError::new_err(error.to_string()),
    }
}
