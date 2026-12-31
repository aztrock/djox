//! `djox.utils.duration`, for Python: `timedelta` to a [`Duration`] and back.

use djox_utils::{Duration, Error};
use pyo3::exceptions::{PyOverflowError, PyValueError};
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::types::PyDelta;

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(duration_string, module)?)?;
    module.add_function(wrap_pyfunction!(duration_iso_string, module)?)?;
    module.add_function(wrap_pyfunction!(duration_microseconds, module)?)?;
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

fn duration_from_python(delta: &Bound<'_, PyDelta>) -> PyResult<Duration> {
    let py = delta.py();
    // `intern!` makes the Python string of the name once and keeps it.
    Ok(Duration {
        days: delta.getattr(intern!(py, "days"))?.extract()?,
        seconds: delta.getattr(intern!(py, "seconds"))?.extract()?,
        microseconds: delta.getattr(intern!(py, "microseconds"))?.extract()?,
    })
}

pub(super) fn duration_to_python(py: Python<'_>, duration: Duration) -> PyResult<Bound<'_, PyDelta>> {
    // A `Duration` is always within these sizes: `as` loses nothing.
    let days = duration.days as i32;
    let seconds = duration.seconds as i32;
    let microseconds = duration.microseconds as i32;
    PyDelta::new(py, days, seconds, microseconds, false)
}

/// The exception Python itself raises for the same problem.
pub(super) fn python_error(error: Error) -> PyErr {
    match error {
        Error::DurationOutOfRange => PyOverflowError::new_err(error.to_string()),
        Error::DateOutOfRange | Error::TimeOutOfRange | Error::OffsetOutOfRange => {
            PyValueError::new_err(error.to_string())
        }
    }
}
