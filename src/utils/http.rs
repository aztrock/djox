//! `djox.utils.http`, for Python.
//!
//! The crate does the usual cases. Odd ones (a wrong type, a number too big,
//! base 64 with stray characters) are handed to the Python function Django
//! itself uses, so the answer or the exception is exactly Django's.
//! Arguments keep Django's names (`s`, `i`), as callers may pass them by name.

use std::borrow::Cow;

use djox_utils::http;
use pyo3::exceptions::{PyAttributeError, PyException, PyLookupError, PyTypeError, PyValueError};
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyFloat, PyInt, PySlice, PyString};

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(http_date, module)?)?;
    module.add_function(wrap_pyfunction!(parse_http_date, module)?)?;
    module.add_function(wrap_pyfunction!(parse_http_date_safe, module)?)?;
    module.add_function(wrap_pyfunction!(base36_to_int, module)?)?;
    module.add_function(wrap_pyfunction!(int_to_base36, module)?)?;
    module.add_function(wrap_pyfunction!(urlsafe_base64_encode, module)?)?;
    module.add_function(wrap_pyfunction!(urlsafe_base64_decode, module)?)?;
    module.add_function(wrap_pyfunction!(parse_etags, module)?)?;
    module.add_function(wrap_pyfunction!(quote_etag, module)?)?;
    module.add_function(wrap_pyfunction!(is_same_domain, module)?)?;
    module.add_function(wrap_pyfunction!(escape_leading_slashes, module)?)?;
    module.add_function(wrap_pyfunction!(content_disposition_header, module)?)?;
    Ok(())
}

/// Seconds since 1970 (now, if `None`) to `"Sun, 06 Nov 1994 08:49:37 GMT"`.
#[pyfunction]
#[pyo3(signature = (epoch_seconds=None))] // `signature` gives the argument its default
fn http_date(py: Python<'_>, epoch_seconds: Option<&Bound<'_, PyAny>>) -> PyResult<String> {
    let value = match epoch_seconds {
        Some(value) => value.clone(),
        // Python's clock, so tests that freeze time freeze this one too.
        None => py.import("time")?.call_method0("time")?,
    };
    let seconds = if let Ok(number) = value.cast::<PyFloat>() {
        Some(number.value())
    } else {
        value.extract::<i64>().ok().map(|whole| whole as f64)
    };
    if let Some(seconds) = seconds
        && let Ok(text) = http::http_date(seconds)
    {
        return Ok(text);
    }
    // Not a time Python accepts: let it raise its own exception.
    let datetime = py.import("datetime")?;
    let utc = datetime.getattr("timezone")?.getattr("utc")?;
    datetime
        .getattr("datetime")?
        .call_method1("fromtimestamp", (&value, utc))?;
    Err(PyValueError::new_err("not a time an HTTP date can hold"))
}

/// An HTTP date to seconds since 1970, or `ValueError`.
#[pyfunction]
fn parse_http_date(date: &Bound<'_, PyString>) -> PyResult<i64> {
    let py = date.py();
    let text = date.to_string_lossy();
    // `|character|` starts a closure, like a `lambda`.
    let is_word_character = |character| is_python_word_character(py, character);
    let Some(fields) = http::read_http_date(&text, is_word_character) else {
        let message = format!("{} is not in a valid HTTP date format", date.repr()?);
        return Err(PyValueError::new_err(message));
    };
    let mut current_year = 0;
    if fields.year < 100 {
        current_year = python_current_year(py)?;
    }
    match fields.timestamp(current_year) {
        Some(seconds) => Ok(seconds),
        None => Err(PyValueError::new_err(format!("{} is not a valid date", date.repr()?))),
    }
}

/// Like `parse_http_date()`, but `None` for anything that isn't a date.
#[pyfunction]
fn parse_http_date_safe(date: &Bound<'_, PyAny>) -> PyResult<Option<i64>> {
    let Ok(date) = date.cast::<PyString>() else {
        return Ok(None);
    };
    match parse_http_date(date) {
        Ok(seconds) => Ok(Some(seconds)),
        // Like `except Exception`: `KeyboardInterrupt` and friends go through.
        Err(error) if error.is_instance_of::<PyException>(date.py()) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Python's `\w`: a letter or a number of any script, or `_`.
fn is_python_word_character(py: Python<'_>, character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_alphanumeric() || character == '_';
    }
    // Which characters are letters depends on Python's Unicode version: ask it.
    let text = PyString::new(py, &character.to_string());
    let answer = text.call_method0(intern!(py, "isalnum"));
    answer.and_then(|answer| answer.extract()).unwrap_or(false)
}

/// `datetime.now(tz=timezone.utc).year`, so tests that mock the clock work.
fn python_current_year(py: Python<'_>) -> PyResult<i64> {
    let datetime = py.import("datetime")?;
    let arguments = PyDict::new(py);
    arguments.set_item("tz", datetime.getattr("timezone")?.getattr("utc")?)?;
    datetime
        .getattr("datetime")?
        .call_method("now", (), Some(&arguments))?
        .getattr("year")?
        .extract()
}

/// Base 36 text to `int`.
#[pyfunction]
fn base36_to_int<'py>(s: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py = s.py();
    if s.len()? > 13 {
        return Err(PyValueError::new_err("Base36 input too large"));
    }
    if let Ok(text) = s.cast::<PyString>() {
        let text = text.to_string_lossy();
        if text.is_ascii()
            && let Ok(number) = http::base36_to_int(&text)
        {
            return Ok(number.into_pyobject(py)?.into_any());
        }
    }
    // Bytes, digits of other scripts and mistakes: Python's `int()` decides.
    py.import("builtins")?.getattr("int")?.call1((s, 36))
}

/// `int`, of any size, to base 36 text.
#[pyfunction]
fn int_to_base36(i: &Bound<'_, PyAny>) -> PyResult<String> {
    // `lt` is Python's `<`, so a text or a `dict` raises `TypeError` here.
    if i.lt(0)? {
        return Err(PyValueError::new_err("Negative base36 conversion input."));
    }
    match i.extract::<u128>() {
        Ok(number) => Ok(http::int_to_base36(number)),
        Err(_) if i.is_instance_of::<PyInt>() => huge_int_to_base36(i),
        // Not an integer, such as a `float`.
        Err(error) => Err(error),
    }
}

/// An `int` past 128 bits: Python takes its last digits off until it fits.
fn huge_int_to_base36(number: &Bound<'_, PyAny>) -> PyResult<String> {
    let divmod = number.py().import("builtins")?.getattr("divmod")?;
    let mut rest = number.clone();
    let mut last_digits = Vec::new();
    loop {
        if let Ok(small) = rest.extract::<u128>() {
            let mut text = http::int_to_base36(small);
            for digit in last_digits.iter().rev() {
                text.push_str(&http::int_to_base36(*digit));
            }
            return Ok(text);
        }
        let (quotient, digit): (Bound<'_, PyAny>, u128) = divmod.call1((rest, 36))?.extract()?;
        last_digits.push(digit);
        rest = quotient;
    }
}

/// Bytes to URL-safe base 64 text, without padding.
#[pyfunction]
fn urlsafe_base64_encode(s: &Bound<'_, PyAny>) -> PyResult<String> {
    let py = s.py();
    if let Ok(bytes) = s.cast::<PyBytes>() {
        return Ok(http::urlsafe_base64_encode(bytes.as_bytes()));
    }
    // `bytearray`, `memoryview`... Python knows which objects hold bytes.
    py.import("base64")?
        .call_method1("urlsafe_b64encode", (s,))?
        .call_method1("rstrip", (PyBytes::new(py, b"\n="),))?
        .call_method1("decode", ("ascii",))?
        .extract()
}

/// URL-safe base 64 text to bytes, or `ValueError`.
#[pyfunction]
fn urlsafe_base64_decode<'py>(s: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py = s.py();
    if let Ok(text) = s.cast::<PyString>()
        && let Ok(text) = text.to_str()
        && let Ok(bytes) = http::urlsafe_base64_decode(text)
    {
        return Ok(PyBytes::new(py, &bytes).into_any());
    }
    // Anything but clean base 64: Python releases differ in what they skip,
    // so the running Python answers, with Django's own steps.
    let encoded = s.call_method0("encode")?;
    let length = encoded.len()?;
    let padded = encoded.call_method1("ljust", (length + length % 4, PyBytes::new(py, b"=")))?;
    let answer = py.import("base64")?.call_method1("urlsafe_b64decode", (padded,));
    let binascii_error = py.import("binascii")?.getattr("Error")?;
    match answer {
        Err(error) if error.is_instance_of::<PyLookupError>(py) || error.value(py).is_instance(&binascii_error)? => {
            // In a tuple: alone, Python would raise `binascii.Error` itself,
            // which is a kind of `ValueError`, instead of a new `ValueError`.
            Err(PyValueError::new_err((error.into_value(py),)))
        }
        other => other,
    }
}

/// The ETags of a header, as a list.
#[pyfunction]
fn parse_etags<'py>(etag_str: &Bound<'py, PyAny>) -> PyResult<Vec<String>> {
    let Ok(text) = etag_str.cast::<PyString>() else {
        return Err(not_a_text(etag_str, "strip"));
    };
    let mut etags = Vec::new();
    for etag in http::parse_etags(text.to_str()?) {
        etags.push(etag.to_string());
    }
    Ok(etags)
}

/// An ETag in quotes, unless it has them already.
#[pyfunction]
fn quote_etag<'py>(etag_str: &Bound<'py, PyString>) -> PyResult<Bound<'py, PyString>> {
    let text = etag_str.to_str()?;
    if http::is_quoted_etag(text) {
        return Ok(etag_str.clone()); // the same Python object, as in Django
    }
    Ok(PyString::new(etag_str.py(), &http::quote_etag(text)))
}

/// Whether a host matches an allowed pattern. A security check.
#[pyfunction]
fn is_same_domain(host: &Bound<'_, PyAny>, pattern: &Bound<'_, PyAny>) -> PyResult<bool> {
    let py = host.py();
    if !pattern.is_truthy()? {
        return Ok(false);
    }
    // Python's `lower()`, not Rust's: their Unicode versions may differ.
    let pattern = pattern.call_method0(intern!(py, "lower"))?;
    if let Ok(host) = host.cast::<PyString>()
        && let Ok(pattern) = pattern.cast::<PyString>()
    {
        return Ok(http::matches_lowercase_pattern(
            &utf8_bytes(host)?,
            &utf8_bytes(pattern)?,
        ));
    }
    // Not two texts (`None`, `bytes`, a lazy string): Django's steps, in Python.
    if pattern.get_item(0)?.eq(".")? {
        let parent_domain = pattern.get_item(PySlice::new(py, 1, isize::MAX, 1))?;
        if host.call_method1("endswith", (&pattern,))?.is_truthy()? || host.eq(parent_domain)? {
            return Ok(true);
        }
    }
    pattern.eq(host)
}

/// A Python text as UTF-8. A `str` may hold half characters ("surrogates"),
/// which plain UTF-8 refuses; "surrogatepass" writes them down anyway, so two
/// texts compare as they do in Python.
///
/// `Cow` is "borrowed or owned": usually Python's own bytes, without a copy.
fn utf8_bytes<'a>(text: &'a Bound<'_, PyString>) -> PyResult<Cow<'a, [u8]>> {
    if let Ok(text) = text.to_str() {
        return Ok(Cow::Borrowed(text.as_bytes()));
    }
    let bytes = text.call_method1("encode", ("utf-8", "surrogatepass"))?;
    Ok(Cow::Owned(bytes.extract()?))
}

/// A path that starts with `//`, made safe to redirect to.
#[pyfunction]
fn escape_leading_slashes<'py>(url: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let Ok(text) = url.cast::<PyString>() else {
        return Err(not_a_text(url, "startswith"));
    };
    match http::escape_leading_slashes(text.to_str()?) {
        Cow::Borrowed(_) => Ok(url.clone()),
        Cow::Owned(escaped) => Ok(PyString::new(url.py(), &escaped).into_any()),
    }
}

/// The value of a `Content-Disposition` header, or `None`.
#[pyfunction]
fn content_disposition_header(
    as_attachment: &Bound<'_, PyAny>,
    filename: &Bound<'_, PyAny>,
) -> PyResult<Option<String>> {
    let mut name = None;
    // `if filename:`, so `None` and `""` mean no name.
    if filename.is_truthy()? {
        let Ok(text) = filename.cast::<PyString>() else {
            return Err(not_a_text(filename, "encode"));
        };
        name = Some(text.to_str()?);
    }
    Ok(http::content_disposition_header(as_attachment.is_truthy()?, name))
}

/// The exception Django gets when it calls a `str` method on something else:
/// `AttributeError` if there is no such method, `TypeError` otherwise (`bytes`).
fn not_a_text(value: &Bound<'_, PyAny>, method: &str) -> PyErr {
    match value.hasattr(method) {
        Ok(true) => PyTypeError::new_err("expected a str"),
        Ok(false) => PyAttributeError::new_err(format!("expected a str, which has '{method}'")),
        Err(error) => error,
    }
}
