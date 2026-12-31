//! One connection to a Redis server.

use std::io::{self, BufReader, ErrorKind, Write};
use std::net::{TcpStream, ToSocketAddrs};

use crate::{Command, Error, Reply, Settings};

/// An open connection, logged in and on the right database.
pub(crate) struct Connection {
    /// The socket. `BufReader` reads a good piece of it at a time, so reading
    /// an answer line by line doesn't ask the system for each line.
    stream: BufReader<TcpStream>,
}

impl Connection {
    /// Connects to the server. Any error here is `NotSent` or `Refused`: the
    /// caller's command hasn't been sent yet.
    pub fn open(settings: &Settings) -> Result<Connection, Error> {
        let stream = connect(settings).map_err(|error| Error::NotSent(error.to_string()))?;
        let mut connection = Connection {
            stream: BufReader::new(stream),
        };
        if let Some(password) = &settings.password {
            let mut log_in = Command::new("AUTH");
            if let Some(username) = &settings.username {
                log_in.add(username.as_bytes());
            }
            log_in.add(password.as_bytes());
            connection.prepare(&log_in)?;
        }
        if settings.database != 0 {
            let mut choose_database = Command::new("SELECT");
            choose_database.add(settings.database.to_string().as_bytes());
            connection.prepare(&choose_database)?;
        }
        Ok(connection)
    }

    /// Runs a command that prepares the connection. Whatever goes wrong, the
    /// caller's own command wasn't sent.
    fn prepare(&mut self, command: &Command) -> Result<(), Error> {
        match self.run(command) {
            Ok(_) => Ok(()),
            Err(error) => Err(Error::NotSent(error.to_string())),
        }
    }

    /// Sends a command and waits for its answer. After any error but
    /// `Refused`, the connection must not be used again: a late answer could
    /// be taken for the next command's.
    pub fn run(&mut self, command: &Command) -> Result<Reply, Error> {
        // Redis only runs a command it has received whole, so a command that
        // couldn't be sent to its end didn't run.
        if let Err(error) = self.stream.get_mut().write_all(&command.to_bytes()) {
            return Err(Error::NotSent(error.to_string()));
        }
        match Reply::read(&mut self.stream) {
            Ok(Reply::Refused(message)) => Err(Error::Refused(message)),
            Ok(reply) => Ok(reply),
            Err(error) if is_timeout(&error) => Err(Error::TimedOut(error.to_string())),
            Err(error) => Err(Error::AnswerLost(error.to_string())),
        }
    }

    /// Whether a connection that was waiting unused still works. Redis closes
    /// unused connections (its `timeout` setting) and restarts; better to know
    /// before sending a command than after.
    pub fn is_open(&self) -> bool {
        let stream = self.stream.get_ref();
        // Look for data without waiting for it. An open connection has none
        // ("it would block"); a closed one says so, with 0 bytes or an error.
        if stream.set_nonblocking(true).is_err() {
            return false;
        }
        let nothing_to_read = match stream.peek(&mut [0]) {
            Ok(_) => false,
            Err(error) => error.kind() == ErrorKind::WouldBlock,
        };
        nothing_to_read && stream.set_nonblocking(false).is_ok()
    }
}

/// Opens the socket. A name like `localhost` may have several addresses
/// (IPv6 and IPv4): the first one that answers is used.
fn connect(settings: &Settings) -> io::Result<TcpStream> {
    let mut last_error = io::Error::new(ErrorKind::NotFound, "the host has no address");
    for address in (settings.host.as_str(), settings.port).to_socket_addrs()? {
        let attempt = match settings.connect_timeout {
            Some(timeout) => TcpStream::connect_timeout(&address, timeout),
            None => TcpStream::connect(address),
        };
        match attempt {
            Ok(stream) => {
                // Send each command at once, instead of waiting to fill a packet.
                stream.set_nodelay(true)?;
                stream.set_read_timeout(settings.answer_timeout)?;
                stream.set_write_timeout(settings.answer_timeout)?;
                return Ok(stream);
            }
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// Systems disagree on what a socket's timeout is called: Linux says "it
/// would block", Windows "timed out".
fn is_timeout(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}
