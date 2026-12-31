//! The functions of `djox.utils`: the `djox-utils` crate, for Python.
//!
//! Each function here converts Python's values to Rust's, the crate does the
//! work, and the answer goes back to Python. One file per module of
//! `djox.utils`:
//!
//! | File           | Its module            |
//! |----------------|-----------------------|
//! | `duration.rs`  | `djox.utils.duration` |
//! | `dateparse.rs` | `djox.utils.dateparse` |
//! | `http.rs`      | `djox.utils.http`     |

use pyo3::prelude::*;

mod dateparse;
mod duration;
mod http;

/// Adds the functions of these files to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    duration::add_functions_to_module(module)?;
    dateparse::add_functions_to_module(module)?;
    http::add_functions_to_module(module)?;
    Ok(())
}
