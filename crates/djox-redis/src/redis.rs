//! `Redis`: runs commands on a server, from any number of threads.

use std::process;
use std::sync::{Mutex, PoisonError};

use crate::connection::Connection;
use crate::{Command, Error, Reply, Settings};

/// A Redis server. Each command takes a connection that nobody is using, or
/// opens one, and gives it back; so there are as many connections as commands
/// ever ran at the same time.
pub struct Redis {
    settings: Settings,
    // `Mutex` is like `threading.Lock`, but it holds what it protects: the
    // connections can't be touched without taking the lock.
    unused: Mutex<UnusedConnections>,
}

/// The open connections nobody is using now.
struct UnusedConnections {
    connections: Vec<Connection>,
    /// The process that opened them. A web server may load Django and then
    /// copy itself (`fork()`, as gunicorn does with `--preload`). The copies
    /// would share these sockets, and read each other's answers.
    process_id: u32,
}

impl Redis {
    /// Doesn't connect yet: the first command does.
    pub fn new(settings: Settings) -> Self {
        Redis {
            settings,
            unused: Mutex::new(UnusedConnections {
                connections: Vec::new(),
                process_id: process::id(),
            }),
        }
    }

    /// Runs a command and waits for its answer.
    pub fn run(&self, command: &Command) -> Result<Reply, Error> {
        let mut connection = match self.take_unused_connection() {
            Some(connection) => connection,
            None => Connection::open(&self.settings)?,
        };
        let answer = connection.run(command);
        // After a lost answer the connection is dropped, which closes it.
        if matches!(answer, Ok(_) | Err(Error::Refused(_))) {
            self.lock_unused().connections.push(connection);
        }
        answer
    }

    fn take_unused_connection(&self) -> Option<Connection> {
        loop {
            // The last one given back, as it is the least likely to be closed.
            // The lock is only held on this line, not while asking the system.
            let connection = self.lock_unused().connections.pop()?;
            if connection.is_open() {
                return Some(connection);
            }
        }
    }

    fn lock_unused(&self) -> std::sync::MutexGuard<'_, UnusedConnections> {
        // A lock is "poisoned" if a thread crashed holding it. A list of
        // connections can't be left half changed, so it is used anyway.
        let mut unused = self.unused.lock().unwrap_or_else(PoisonError::into_inner);
        if unused.process_id != process::id() {
            // This process is a copy: close its side of the sockets. The
            // original process keeps using its own.
            unused.connections.clear();
            unused.process_id = process::id();
        }
        unused
    }
}

#[cfg(test)]
mod tests {
    //! These run against a small fake server, which can do what a real one
    //! rarely does (hang up, stay silent). The tests on a real Redis are in
    //! Python: `tests/integration/test_redis_cache.py`.

    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;
    use std::time::Duration;

    use super::*;

    /// Starts a server that handles its connections, one at a time, with
    /// `on_connection`, and returns the settings to reach it.
    fn fake_server(on_connection: impl Fn(usize, TcpStream) + Send + 'static) -> Settings {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for (number, stream) in listener.incoming().enumerate() {
                on_connection(number, stream.unwrap());
            }
        });
        Settings {
            host: "127.0.0.1".to_string(),
            port,
            answer_timeout: Some(Duration::from_millis(200)),
            ..Settings::default() // the other settings as usual
        }
    }

    /// Reads a command (they are short, so it comes in one piece).
    fn receive(stream: &mut TcpStream) -> String {
        let mut bytes = [0; 1000];
        let length = stream.read(&mut bytes).unwrap();
        String::from_utf8_lossy(&bytes[..length]).into_owned()
    }

    #[test]
    fn a_connection_is_used_again() {
        let settings = fake_server(|number, mut stream| {
            while !receive(&mut stream).is_empty() {
                stream.write_all(format!(":{number}\r\n").as_bytes()).unwrap();
            }
        });
        let redis = Redis::new(settings);
        for _ in 0..3 {
            assert_eq!(redis.run(&Command::new("PING")), Ok(Reply::Integer(0)));
        }
    }

    #[test]
    fn a_connection_the_server_closed_is_replaced() {
        let settings = fake_server(|number, mut stream| {
            receive(&mut stream);
            stream.write_all(format!(":{number}\r\n").as_bytes()).unwrap();
            // Here `stream` goes away, which closes the connection.
        });
        let redis = Redis::new(settings);
        assert_eq!(redis.run(&Command::new("PING")), Ok(Reply::Integer(0)));
        thread::sleep(Duration::from_millis(50)); // let the closing arrive
        assert_eq!(redis.run(&Command::new("PING")), Ok(Reply::Integer(1)));
    }

    #[test]
    fn a_refused_command_keeps_the_connection() {
        let settings = fake_server(|number, mut stream| {
            while !receive(&mut stream).is_empty() {
                stream.write_all(format!("-ERR {number}\r\n").as_bytes()).unwrap();
            }
        });
        let redis = Redis::new(settings);
        for _ in 0..2 {
            let refused = Err(Error::Refused("ERR 0".to_string()));
            assert_eq!(redis.run(&Command::new("PING")), refused);
        }
    }

    #[test]
    fn a_late_answer_is_never_taken_for_the_next_commands() {
        let settings = fake_server(|number, mut stream| {
            // Only the first connection is slow; its answer comes too late.
            thread::spawn(move || {
                receive(&mut stream);
                if number == 0 {
                    thread::sleep(Duration::from_millis(300));
                }
                let _ = stream.write_all(format!(":{number}\r\n").as_bytes());
                thread::sleep(Duration::from_secs(1));
            });
        });
        let redis = Redis::new(settings);
        assert!(matches!(redis.run(&Command::new("PING")), Err(Error::TimedOut(_))));
        thread::sleep(Duration::from_millis(200));
        assert_eq!(redis.run(&Command::new("PING")), Ok(Reply::Integer(1)));
    }

    #[test]
    fn hanging_up_before_the_answer_is_a_lost_answer() {
        let settings = fake_server(|_, mut stream| {
            receive(&mut stream);
        });
        let answer = Redis::new(settings).run(&Command::new("INCR"));
        assert!(matches!(answer, Err(Error::AnswerLost(_))));
    }

    #[test]
    fn without_a_server_the_command_is_not_sent() {
        // Port 1 is reserved, and nothing listens there.
        let settings = Settings {
            host: "127.0.0.1".to_string(),
            port: 1,
            ..Settings::default()
        };
        let answer = Redis::new(settings).run(&Command::new("PING"));
        assert!(matches!(answer, Err(Error::NotSent(_))));
    }

    #[test]
    fn a_new_connection_logs_in_and_chooses_its_database() {
        let settings = Settings {
            username: Some("ann".to_string()),
            password: Some("secret".to_string()),
            database: 3,
            ..fake_server(|_, mut stream| {
                assert!(receive(&mut stream).contains("AUTH\r\n$3\r\nann\r\n$6\r\nsecret"));
                stream.write_all(b"+OK\r\n").unwrap();
                assert!(receive(&mut stream).contains("SELECT\r\n$1\r\n3"));
                stream.write_all(b"+OK\r\n").unwrap();
                receive(&mut stream);
                stream.write_all(b"+PONG\r\n").unwrap();
            })
        };
        let answer = Redis::new(settings).run(&Command::new("PING"));
        assert_eq!(answer, Ok(Reply::Text("PONG".to_string())));
    }

    #[test]
    fn a_wrong_password_means_the_command_was_not_sent() {
        let settings = Settings {
            password: Some("wrong".to_string()),
            ..fake_server(|_, mut stream| {
                receive(&mut stream);
                stream.write_all(b"-WRONGPASS invalid\r\n").unwrap();
            })
        };
        let answer = Redis::new(settings).run(&Command::new("GET"));
        assert_eq!(answer, Err(Error::NotSent("WRONGPASS invalid".to_string())));
    }
}
