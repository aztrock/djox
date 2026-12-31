//! What can go wrong in this crate.

use std::fmt;

/// An error, named by its reason. An `enum` with cases is like a small family
/// of exception classes: whoever gets one can `match` on which it is.
#[derive(Debug, Clone, PartialEq)] // written for us: a debug print, `.clone()` and `==`
pub enum Error {
    /// A duration outside Python's limits (999,999,999 days). Python raises `OverflowError`.
    DurationOutOfRange,
}

/// The message of each error. `Display` is like Python's `__str__`.
impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::DurationOutOfRange => write!(formatter, "a duration can't be longer than 999999999 days"),
        }
    }
}

/// Marks `Error` as an error type, so it works with Rust's `?` and other libraries.
impl std::error::Error for Error {}
