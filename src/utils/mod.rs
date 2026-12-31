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
//! | `html.rs`      | `djox.utils.html`     |
//! | `text.rs`      | `djox.utils.text`     |
//! | `numberformat.rs` | `djox.utils.numberformat` |
//! | `dateformat.rs` | `djox.utils.dateformat` |
//! | `encoding.rs`  | `djox.utils.encoding` |
//! | `python_characters.rs` | Questions about a character, for Python to answer |

use pyo3::prelude::*;

mod dateformat;
mod dateparse;
mod duration;
mod encoding;
mod html;
mod http;
mod numberformat;
mod python_characters;
mod text;

/// Adds the functions of these files to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    duration::add_functions_to_module(module)?;
    dateparse::add_functions_to_module(module)?;
    http::add_functions_to_module(module)?;
    html::add_functions_to_module(module)?;
    text::add_functions_to_module(module)?;
    numberformat::add_functions_to_module(module)?;
    dateformat::add_functions_to_module(module)?;
    encoding::add_functions_to_module(module)?;
    Ok(())
}
