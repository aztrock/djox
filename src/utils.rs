//! The functions of `djox.utils`: the `djox-utils` crate, for Python.
//!
//! Each function here only converts: Python's values to the crate's (a
//! `timedelta` to a [`Duration`]), the crate does the work, and the answer
//! goes back to Python.

use djox_utils::isoformat::datetime_from_isoformat;
use djox_utils::{DateTime, Duration, Error, IsoRules, Time, TimeZone};
use pyo3::exceptions::{PyOverflowError, PyValueError};
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDate, PyDateTime, PyDelta, PyString, PyTime, PyType, PyTzInfo};

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(duration_string, module)?)?;
    module.add_function(wrap_pyfunction!(duration_iso_string, module)?)?;
    module.add_function(wrap_pyfunction!(duration_microseconds, module)?)?;
    module.add_function(wrap_pyfunction!(parse_duration, module)?)?;
    module.add_function(wrap_pyfunction!(parse_date, module)?)?;
    module.add_function(wrap_pyfunction!(parse_time, module)?)?;
    module.add_function(wrap_pyfunction!(parse_datetime, module)?)?;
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
        Error::DateOutOfRange | Error::TimeOutOfRange | Error::OffsetOutOfRange => {
            PyValueError::new_err(error.to_string())
        }
    }
}

/// Text to `date`, or `None` if it isn't written like one.
#[pyfunction]
fn parse_date<'py>(value: &Bound<'py, PyString>) -> PyResult<Option<Bound<'py, PyDate>>> {
    let py = value.py();
    // See `datetime_with_surrogate()`: here no such text is read.
    let Ok(text) = value.to_str() else { return Ok(None) };
    let found = djox_utils::dateparse::parse_date(text, iso_rules(py)?).map_err(python_error)?;
    // `map` changes the date inside the `Option`, if there is one, and
    // `transpose` turns "maybe a result" into "a result of maybe".
    found
        .map(|date| PyDate::new(py, date.year, date.month, date.day))
        .transpose()
}

/// Text to `time`, or `None` if it isn't written like one.
#[pyfunction]
fn parse_time<'py>(value: &Bound<'py, PyString>) -> PyResult<Option<Bound<'py, PyTime>>> {
    let py = value.py();
    // See `datetime_with_surrogate()`: here no such text is read.
    let Ok(text) = value.to_str() else { return Ok(None) };
    let found = djox_utils::dateparse::parse_time(text, iso_rules(py)?).map_err(python_error)?;
    found.map(|time| time_to_python(py, time)).transpose()
}

/// Text to `datetime`, or `None` if it isn't written like one. With an offset,
/// the `datetime` has a `datetime.timezone`.
#[pyfunction]
fn parse_datetime<'py>(value: &Bound<'py, PyString>) -> PyResult<Option<Bound<'py, PyDateTime>>> {
    let py = value.py();
    let found = match value.to_str() {
        Ok(text) => djox_utils::dateparse::parse_datetime(text, iso_rules(py)?).map_err(python_error)?,
        Err(_) => datetime_with_surrogate(value)?,
    };
    let Some(found) = found else { return Ok(None) };
    let time_zone = match &found.time_zone {
        Some(time_zone) => Some(time_zone_to_python(py, time_zone)?),
        None => None,
    };
    let moment = PyDateTime::new(
        py,
        found.date.year,
        found.date.month,
        found.date.day,
        found.time.hour,
        found.time.minute,
        found.time.second,
        found.time.microsecond,
        time_zone.as_ref(),
    )?;
    Ok(Some(moment))
}

/// Reads a `str` that holds a half character (a "surrogate"), which Rust's
/// text can't.
///
/// Django's patterns never match one. Python's `datetime.fromisoformat()`
/// accepts a single one between date and time: it looks for it at positions 7,
/// 8 and 10, reads it as a `"T"`, and refuses any other. So does this.
fn datetime_with_surrogate(value: &Bound<'_, PyString>) -> PyResult<Option<DateTime>> {
    // In UTF-32 every character is four bytes, surrogates too.
    let encoded = value.call_method1("encode", ("utf-32-le", "surrogatepass"))?;
    let bytes: Vec<u8> = encoded.extract()?;
    let mut text = String::new();
    let mut has_replaced_one = false;
    for (position, four_bytes) in bytes.chunks_exact(4).enumerate() {
        let code = u32::from_le_bytes([four_bytes[0], four_bytes[1], four_bytes[2], four_bytes[3]]);
        // `from_u32` gives `None` for a surrogate.
        match char::from_u32(code) {
            Some(character) => text.push(character),
            None if !has_replaced_one && matches!(position, 7 | 8 | 10) => {
                text.push('T');
                has_replaced_one = true;
            }
            None => return Ok(None),
        }
    }
    Ok(datetime_from_isoformat(&text, iso_rules(value.py())?))
}

/// How this Python's `fromisoformat()` reads. Its patch releases differ too,
/// so it is asked, once, rather than guessed from the version number.
fn iso_rules(py: Python<'_>) -> PyResult<IsoRules> {
    // A `PyOnceLock` is filled the first time and then kept, like `@functools.cache`.
    static RULES: PyOnceLock<IsoRules> = PyOnceLock::new();
    RULES
        .get_or_try_init(py, || {
            let datetime = py.import("datetime")?;
            let date = datetime.getattr("date")?;
            let time = datetime.getattr("time")?;
            let reads = |class: &Bound<'_, PyAny>, text: &str| -> PyResult<bool> {
                match class.call_method1("fromisoformat", (text,)) {
                    Ok(_) => Ok(true),
                    Err(error) if error.is_instance_of::<PyValueError>(py) => Ok(false),
                    Err(error) => Err(error),
                }
            };
            // Half a second ahead of UTC: a Python that drops it answers UTC, which is zero.
            let tiny_offset = time.call_method1("fromisoformat", ("10+00:00:00.5",))?;
            let tiny_offset = tiny_offset.call_method0("utcoffset")?;
            Ok(IsoRules {
                accepts_hour_24: reads(&time, "24:00")?,
                refuses_fraction_without_seconds: !reads(&time, "10.5")?,
                refuses_empty_fraction: !reads(&time, "10:20:30.+05")?,
                refuses_colon_after_seconds: !reads(&time, "10:20:30:40")?,
                keeps_offsets_under_a_second: tiny_offset.is_truthy()?,
                refuses_text_after_date: !reads(&date, "20120423ab")?,
                refuses_text_after_z: !reads(&time, "10Z\0x")?,
            })
        })
        .copied()
}

fn time_to_python(py: Python<'_>, time: Time) -> PyResult<Bound<'_, PyTime>> {
    PyTime::new(py, time.hour, time.minute, time.second, time.microsecond, None)
}

/// `datetime.timezone(offset)`, with a name if the zone has one. Without one,
/// Python answers `datetime.timezone.utc` for an offset of zero.
fn time_zone_to_python<'py>(py: Python<'py>, time_zone: &TimeZone) -> PyResult<Bound<'py, PyTzInfo>> {
    static TIMEZONE: PyOnceLock<Py<PyType>> = PyOnceLock::new();
    let timezone = TIMEZONE.import(py, "datetime", "timezone")?;
    let offset = duration_to_python(py, time_zone.offset)?;
    let made = match &time_zone.name {
        Some(name) => timezone.call1((offset, name))?,
        None => timezone.call1((offset,))?,
    };
    // `cast_into` is a checked "treat this object as a `tzinfo`".
    Ok(made.cast_into()?)
}
