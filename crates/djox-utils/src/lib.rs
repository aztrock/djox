//! Pieces of `django.utils`, in plain Rust.
//!
//! This crate knows nothing about Python: a Rust program can use it alone.
//! The Python extension (`src/utils/`) turns its types into Python's, and
//! `djox.utils` is what Python code imports. Files and functions keep
//! Django's names, so each one is easy to compare with the original.
//!
//! | File           | What it does                                                 |
//! |----------------|--------------------------------------------------------------|
//! | `duration.rs`  | [`Duration`] (Python's `timedelta`), and writing it as text   |
//! | `dateparse.rs` | Reading dates, times and durations from text                 |
//! | `http/`        | HTTP dates, ETags, base 36 and 64, and other HTTP helpers    |
//! | `html/`        | Escaping and other HTML helpers                              |
//! | `text/`        | Slugs, wrapping, truncating and other text helpers           |
//! | `numberformat.rs` | A number written with its separators                      |
//! | `dateformat/`  | A date or time written following `"j N Y"`                   |
//! | `encoding/`    | Text to URL percent codes and back                           |
//! | `python_text.rs` | What Python calls a space and a line end                   |
//! | `digits.rs`    | Digits of other scripts (`"٣"`) to ASCII ones (`"3"`)        |
//! | `error.rs`     | [`Error`]: what can go wrong                                  |
//! | `datetime.rs`  | [`Date`], [`Time`] and [`DateTime`], like Python's           |
//! | `isoformat.rs` | Python's `fromisoformat()`, which `dateparse.rs` tries first  |

mod digits;
mod error;
mod python_text;

pub mod dateformat;
pub mod dateparse;
pub mod datetime;
pub mod duration;
pub mod encoding;
pub mod html;
pub mod http;
pub mod isoformat;
pub mod numberformat;
pub mod text;

pub use datetime::{Date, DateTime, Time, TimeZone};
pub use duration::Duration;
pub use error::Error;
pub use isoformat::IsoRules;
