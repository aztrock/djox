//! Redis' answers, read from the bytes the server sends.
//!
//! The first character says what kind of answer it is (Redis' protocol, RESP 2):
//!
//! | First | Answer                  | Example                    |
//! |-------|-------------------------|----------------------------|
//! | `+`   | A short text            | `+OK`                      |
//! | `-`   | An error                | `-WRONGTYPE Operation ...` |
//! | `:`   | A whole number          | `:42`                      |
//! | `$`   | Bytes, length first     | `$4`, then `name`          |
//! | `*`   | A list of answers       | `*2`, then 2 answers       |
//!
//! A length of -1 means "nothing here": the key doesn't exist.

use std::io::{BufRead, Error, ErrorKind, Read, Result};

/// What Redis answered.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// The key doesn't exist, or `SET ... NX` didn't set it. Python's `None`.
    Nothing,
    /// A short text, nearly always `OK`.
    Text(String),
    /// The server refused the command, and says why.
    Refused(String),
    Integer(i64),
    Bytes(Vec<u8>),
    List(Vec<Reply>),
}

impl Reply {
    /// Reads one whole answer.
    // `reader` can be anything with lines to read (`impl BufRead` is like a
    // `Protocol` in Python): a connection, or plain bytes in the tests.
    // `Result` is "a value or an error"; the `?` below return the error now,
    // like letting an exception propagate.
    pub(crate) fn read(reader: &mut impl BufRead) -> Result<Reply> {
        let line = read_line(reader)?;
        // The line's first character, and what is after it.
        let Some((kind, rest)) = line.split_at_checked(1) else {
            return Err(not_redis("an empty line"));
        };
        match kind {
            "+" => Ok(Reply::Text(rest.to_string())),
            "-" => Ok(Reply::Refused(rest.to_string())),
            ":" => Ok(Reply::Integer(read_number(rest)?)),
            "$" => match read_length(rest)? {
                None => Ok(Reply::Nothing),
                Some(length) => Ok(Reply::Bytes(read_bytes(reader, length)?)),
            },
            "*" => match read_length(rest)? {
                None => Ok(Reply::Nothing),
                Some(length) => {
                    let mut replies = Vec::new();
                    for _ in 0..length {
                        replies.push(Reply::read(reader)?);
                    }
                    Ok(Reply::List(replies))
                }
            },
            _ => Err(not_redis("an unknown kind of answer")),
        }
    }
}

/// Reads up to `\r\n`, and returns the text before it.
fn read_line(reader: &mut impl BufRead) -> Result<String> {
    let mut line = Vec::new();
    reader.read_until(b'\n', &mut line)?;
    if !line.ends_with(b"\r\n") {
        return Err(connection_closed());
    }
    line.truncate(line.len() - 2);
    // An error message may quote a key that isn't UTF-8; the odd bytes become "\u{fffd}".
    Ok(String::from_utf8_lossy(&line).into_owned())
}

/// Reads `length` bytes and the `\r\n` after them.
fn read_bytes(reader: &mut impl BufRead, length: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    // `take()` stops after that many bytes. Memory grows as they arrive, so
    // a wrong length can't make us ask for a huge piece at once.
    reader.take(length).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != length {
        return Err(connection_closed());
    }
    let mut line_end = [0; 2];
    reader.read_exact(&mut line_end)?;
    if &line_end != b"\r\n" {
        return Err(not_redis("bytes longer than their length"));
    }
    Ok(bytes)
}

fn read_number(text: &str) -> Result<i64> {
    // `parse()` is Python's `int(text)`; `map_err` changes its error into ours.
    text.parse().map_err(|_| not_redis("a number that isn't one"))
}

/// A length, or `None` for -1.
fn read_length(text: &str) -> Result<Option<u64>> {
    let number = read_number(text)?;
    if number == -1 {
        return Ok(None);
    }
    match u64::try_from(number) {
        Ok(length) => Ok(Some(length)),
        Err(_) => Err(not_redis("a negative length")),
    }
}

fn connection_closed() -> Error {
    Error::new(ErrorKind::UnexpectedEof, "the server closed the connection")
}

fn not_redis(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, format!("the server sent {what}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads an answer from plain bytes.
    fn read(mut bytes: &[u8]) -> Result<Reply> {
        Reply::read(&mut bytes)
    }

    #[test]
    fn reads_every_kind_of_answer() {
        assert_eq!(read(b"+OK\r\n").unwrap(), Reply::Text("OK".to_string()));
        assert_eq!(read(b":-42\r\n").unwrap(), Reply::Integer(-42));
        assert_eq!(read(b"$4\r\nname\r\n").unwrap(), Reply::Bytes(b"name".to_vec()));
        assert_eq!(read(b"$0\r\n\r\n").unwrap(), Reply::Bytes(Vec::new()));
        assert_eq!(read(b"$-1\r\n").unwrap(), Reply::Nothing);
        assert_eq!(read(b"-ERR no\r\n").unwrap(), Reply::Refused("ERR no".to_string()));
    }

    #[test]
    fn bytes_may_hold_line_ends() {
        assert_eq!(read(b"$4\r\na\r\nb\r\n").unwrap(), Reply::Bytes(b"a\r\nb".to_vec()));
    }

    #[test]
    fn a_list_may_have_missing_values() {
        let expected = Reply::List(vec![Reply::Bytes(b"a".to_vec()), Reply::Nothing]);
        assert_eq!(read(b"*2\r\n$1\r\na\r\n$-1\r\n").unwrap(), expected);
    }

    #[test]
    fn an_answer_cut_short_is_an_error() {
        let answers: [&[u8]; 6] = [b"", b"+O", b"$4\r\nna", b"$4\r\nname", b"*2\r\n:1\r\n", b":1\n"];
        for answer in answers {
            assert_eq!(read(answer).unwrap_err().kind(), ErrorKind::UnexpectedEof);
        }
    }

    #[test]
    fn something_that_is_not_redis_is_an_error() {
        let answers: [&[u8]; 5] = [
            b"HTTP/1.1 400 Bad Request\r\n",
            b"\r\n",
            b":one\r\n",
            b"$-2\r\n",
            b"$1\r\nname\r\n",
        ];
        for answer in answers {
            assert_eq!(read(answer).unwrap_err().kind(), ErrorKind::InvalidData);
        }
    }
}
