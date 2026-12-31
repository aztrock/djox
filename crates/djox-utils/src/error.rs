//! What can go wrong in this crate.

use std::fmt;

/// An error, named by its reason. An `enum` with cases is like a small family
/// of exception classes: whoever gets one can `match` on which it is.
#[derive(Debug, Clone, PartialEq)] // written for us: a debug print, `.clone()` and `==`
pub enum Error {
    /// A duration outside Python's limits (999,999,999 days). Python raises `OverflowError`.
    DurationOutOfRange,
    /// A day that doesn't exist, like April 31st. Python raises `ValueError`.
    DateOutOfRange,
    /// A time that doesn't exist, like `09:15:90`. Python raises `ValueError`.
    TimeOutOfRange,
    /// A time zone a whole day or more from UTC. Python raises `ValueError`.
    OffsetOutOfRange,
}

/// The message of each error. `Display` is like Python's `__str__`.
impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::DurationOutOfRange => write!(formatter, "a duration can't be longer than 999999999 days"),
            Error::DateOutOfRange => write!(formatter, "there is no such date"),
            Error::TimeOutOfRange => write!(formatter, "there is no such time"),
            Error::OffsetOutOfRange => write!(formatter, "a time zone's offset must be less than 24 hours"),
        }
    }
}

/// Marks `Error` as an error type, so it works with Rust's `?` and other libraries.
impl std::error::Error for Error {}
