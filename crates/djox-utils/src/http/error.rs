//! What can go wrong in the HTTP helpers.

use std::fmt;

/// An error, named by its reason. Django raises `ValueError` for these.
#[derive(Debug, Clone, PartialEq)] // written for us: a debug print, `.clone()` and `==`
pub enum HttpError {
    /// The text isn't written in any of the three HTTP date formats.
    NotAnHttpDate,
    /// The text has the shape of a date, but no such date or time exists.
    InvalidDate,
    /// A time before year 1 or after year 9999.
    TimestampOutOfRange,
    /// More than 13 base 36 digits: more than any 64-bit number needs.
    Base36TooLarge,
    /// The text isn't a base 36 number.
    NotBase36,
    /// The text isn't base 64.
    NotBase64,
}

/// The message of each error. `Display` is like Python's `__str__`.
impl fmt::Display for HttpError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            HttpError::NotAnHttpDate => "not in a valid HTTP date format",
            HttpError::InvalidDate => "not a valid date",
            HttpError::TimestampOutOfRange => "the time is outside years 1 to 9999",
            HttpError::Base36TooLarge => "Base36 input too large",
            HttpError::NotBase36 => "not a base 36 number",
            HttpError::NotBase64 => "not a base 64 text",
        };
        write!(formatter, "{message}")
    }
}

/// Marks `HttpError` as an error type, so it works with Rust's `?` and other libraries.
impl std::error::Error for HttpError {}
