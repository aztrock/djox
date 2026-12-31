//! The Python extension of djox (`djox._core`).
//!
//! The backends (the `djox` crate) know nothing about Python. This crate turns
//! their methods into Python awaitables, and converts values and errors.
//!
//! | File          | What it does                                                   |
//! |---------------|----------------------------------------------------------------|
//! | `database.rs`   | `djox.Database`: the async class around a backend's `Database`, and `RowStream` |
//! | `answers.rs`    | Finishing an `asyncio.Future` when a backend answers           |
//! | `connection.rs` | `djox.Connection`: one SQLite connection for sync code (Django's ORM) |
//! | `cursor.rs`     | `djox.Cursor`: runs statements on a `Connection`, hands back rows |
//! | `functions.rs`  | Python functions and aggregates as SQL functions               |
//! | `results.rs`    | `djox.ResultBuilder`: rows to model instances (with `select_related()` objects), tuples or dicts, for the fast lane |
//! | `conversions.rs` | Django's date, time, decimal and boolean converters, in Rust |
//! | `serializers.rs` | `djox.SerializerPlan`: objects to dicts, for `djox.rest_framework` |
//! | `redis.rs`      | `djox._core.Redis`: the `djox-redis` crate, for `djox.cache` |
//! | `threads.rs`    | Taking the GIL from djox's worker threads, quickly             |
//! | `values.rs`   | Python values to djox values and back; rows to lists of tuples  |
//! | `utils/`      | The functions of `djox.utils`: the `djox-utils` crate, for Python |
//! | `errors.rs`   | The Python exception classes (`djox.DatabaseError`...)          |

use pyo3::prelude::*;

mod answers;
mod connection;
mod conversions;
mod cursor;
mod database;
mod errors;
mod functions;
mod redis;
mod results;
mod serializers;
mod threads;
mod utils;
mod values;

/// The module Python imports as `djox._core`.
#[pymodule]
fn _core(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<database::PythonDatabase>()?;
    module.add_class::<database::Executed>()?;
    module.add_class::<database::RowStream>()?;
    module.add_class::<connection::PythonConnection>()?;
    module.add_class::<cursor::Cursor>()?;
    module.add_class::<results::ResultBuilder>()?;
    module.add_class::<results::RelatedModel>()?;
    module.add_class::<serializers::SerializerPlan>()?;
    // The version of the SQLite bundled in djox, like `"3.54.1"`.
    module.add("sqlite_version", djox::sqlite::sqlite_version())?;
    redis::add_to_module(module)?;
    module.add_function(wrap_pyfunction!(threads::finish_answers, module)?)?;
    module.add_function(wrap_pyfunction!(threads::forget_threads_after_fork, module)?)?;
    utils::add_functions_to_module(module)?;
    errors::add_exceptions_to_module(module)?;
    Ok(())
}
