//! `djox.utils.encoding`, for Python.
//!
//! The arguments are plain texts or bytes: `src/djox/utils/encoding.py` does
//! what is about Python objects and Django (`None`, lazy texts). A text with
//! half a character (a "surrogate") raises `UnicodeEncodeError` here.

use djox_utils::encoding;
use pyo3::prelude::*;
use pyo3::types::PyBytes;

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(iri_to_uri, module)?)?;
    module.add_function(wrap_pyfunction!(uri_to_iri, module)?)?;
    module.add_function(wrap_pyfunction!(escape_uri_path, module)?)?;
    module.add_function(wrap_pyfunction!(filepath_to_uri, module)?)?;
    module.add_function(wrap_pyfunction!(repercent_broken_unicode, module)?)?;
    Ok(())
}

/// A text as ASCII, with percent codes.
#[pyfunction]
fn iri_to_uri(iri: &str) -> String {
    encoding::iri_to_uri(iri)
}

/// The bytes of a URI as text. `&[u8]` borrows Python's `bytes`.
#[pyfunction]
fn uri_to_iri(uri: &[u8]) -> String {
    encoding::uri_to_iri(uri)
}

/// The path of a URL, quoted.
#[pyfunction]
fn escape_uri_path(path: &str) -> String {
    encoding::escape_uri_path(path)
}

/// A file path as part of a URL.
#[pyfunction]
fn filepath_to_uri(path: &str) -> String {
    encoding::filepath_to_uri(path)
}

/// The bytes with those that are not valid UTF-8 as percent codes.
#[pyfunction]
fn repercent_broken_unicode<'py>(py: Python<'py>, path: &[u8]) -> Bound<'py, PyBytes> {
    PyBytes::new(py, encoding::repercent_broken_unicode(path).as_bytes())
}
