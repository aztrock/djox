//! Where the Redis server is, and how to log in.

use std::time::Duration;

/// The settings of a Redis server. `Settings::default()` is a server on this
/// machine, on Redis' usual port, without a password.
// `derive` writes code for us: `Clone` is Python's `copy.copy()`. There is no
// `Debug` (like `repr()`) on purpose: it would show the password.
#[derive(Clone)]
pub struct Settings {
    pub host: String,
    pub port: u16,
    /// Redis has numbered databases; 0 is the usual one.
    pub database: u32,
    pub username: Option<String>, // `Option<T>` is "`T` or `None`"
    pub password: Option<String>,
    /// How long to wait for a connection. `None` waits as long as the system does.
    pub connect_timeout: Option<Duration>,
    /// How long to wait for the server to send or take data. `None` waits forever.
    pub answer_timeout: Option<Duration>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            host: "localhost".to_string(),
            port: 6379,
            database: 0,
            username: None,
            password: None,
            connect_timeout: Some(Duration::from_secs(5)),
            answer_timeout: Some(Duration::from_secs(5)),
        }
    }
}
