//! A small Redis client, in plain Rust (no Python inside).
//!
//! It does what a cache needs: send one command, read its answer. No cluster,
//! no TLS, no subscriptions. A call blocks its thread until Redis answers.
//!
//! | File            | What it does                                                |
//! |-----------------|-------------------------------------------------------------|
//! | `redis.rs`      | `Redis`: runs commands, and keeps the open connections      |
//! | `connection.rs` | One connection to the server: open, send, receive           |
//! | `command.rs`    | A command (`SET`, a key, a value), as Redis wants it written |
//! | `reply.rs`      | Redis' answer, read from the bytes it sends                 |
//! | `settings.rs`   | Where the server is, and how to log in                      |
//! | `error.rs`      | What can go wrong, and whether the command may have run     |
//!
//! ```no_run
//! use djox_redis::{Command, Redis, Settings};
//!
//! let redis = Redis::new(Settings::default());
//! let mut command = Command::new("GET");
//! command.add(b"greeting");
//! let reply = redis.run(&command);
//! ```

mod command;
mod connection;
mod error;
mod redis;
mod reply;
mod settings;

pub use command::Command;
pub use error::Error;
pub use redis::Redis;
pub use reply::Reply;
pub use settings::Settings;
