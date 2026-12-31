//! What can go wrong with a command.
//!
//! The question that matters after an error is "did the command run?". If it
//! surely didn't, it can be sent again. If nobody knows, sending `INCR` again
//! could count twice. Each kind of error answers that question.

use std::fmt;

/// Why a command has no answer.
// An `enum` is one of several cases, and each may carry data.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The command never reached the server (no connection): it didn't run.
    NotSent(String),
    /// The server said no, like `WRONGTYPE ...`: the command changed nothing.
    Refused(String),
    /// The command was sent, but the connection broke: it may have run.
    AnswerLost(String),
    /// The command was sent, but the answer took too long: it may have run.
    TimedOut(String),
}

// How the error is written for people, like Python's `__str__`.
impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotSent(message) => write!(formatter, "the command was not sent: {message}"),
            Error::Refused(message) => write!(formatter, "{message}"),
            Error::AnswerLost(message) => write!(formatter, "the answer was lost: {message}"),
            Error::TimedOut(message) => write!(formatter, "the answer took too long: {message}"),
        }
    }
}

// Tells Rust this type is an error, like inheriting from `Exception`.
impl std::error::Error for Error {}
