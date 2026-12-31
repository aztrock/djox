//! A Redis command, written the way Redis reads it.
//!
//! Redis' protocol (RESP) sends a command as a list of texts, each with its
//! length first. `GET name` is:
//!
//! ```text
//! *2        a list of 2 parts
//! $3        a part of 3 bytes
//! GET
//! $4        a part of 4 bytes
//! name
//! ```
//!
//! with `\r\n` after every line. As lengths come first, a part may hold any
//! bytes, line ends included, and can't be mistaken for another command.

/// A command and its arguments: `SET`, a key, a value...
pub struct Command {
    part_count: usize,
    /// The parts, already written with their lengths.
    parts: Vec<u8>, // `Vec<u8>` is like Python's `bytearray`
}

impl Command {
    /// A command without arguments yet, like `Command::new("GET")`.
    pub fn new(name: &str) -> Self {
        let mut command = Command {
            part_count: 0,
            parts: Vec::new(),
        };
        command.add(name.as_bytes());
        command
    }

    /// Adds an argument.
    // `&mut self` means this method changes the command. `&[u8]` borrows
    // bytes from the caller, without copying them first.
    pub fn add(&mut self, argument: &[u8]) {
        self.part_count += 1;
        self.parts
            .extend_from_slice(format!("${}\r\n", argument.len()).as_bytes());
        self.parts.extend_from_slice(argument);
        self.parts.extend_from_slice(b"\r\n");
    }

    /// The whole command, as bytes to send.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = format!("*{}\r\n", self.part_count).into_bytes();
        bytes.extend_from_slice(&self.parts);
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_a_list_of_parts_with_their_lengths() {
        let mut command = Command::new("GET");
        command.add(b"name");
        assert_eq!(command.to_bytes(), b"*2\r\n$3\r\nGET\r\n$4\r\nname\r\n");
    }

    #[test]
    fn a_line_end_inside_an_argument_is_only_data() {
        let mut command = Command::new("GET");
        command.add(b"a\r\nb");
        assert_eq!(command.to_bytes(), b"*2\r\n$3\r\nGET\r\n$4\r\na\r\nb\r\n");
    }
}
