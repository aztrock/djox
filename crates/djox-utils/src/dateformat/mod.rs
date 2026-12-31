//! Django's `django/utils/dateformat.py`: writing a date or time following a
//! format string like `"j N Y, H:i"`, one job per file.
//!
//! | File          | What it does                                              |
//! |---------------|-----------------------------------------------------------|
//! | `pieces.rs`   | Splitting a format string into texts and specifiers       |
//! | `write.rs`    | Writing those pieces for one [`Moment`]                   |
//! | `moment.rs`   | [`Moment`]: the date, time and time zone to write         |
//! | `words.rs`    | [`Words`]: month and weekday names, translated or English |
//! | `calendar.rs` | Weekdays, ISO weeks and days since 1970                   |
//!
//! ```
//! use djox_utils::Date;
//! use djox_utils::dateformat::{English, Moment, split_format, write_pieces};
//!
//! let moment = Moment {
//!     date: Some(Date { year: 1979, month: 7, day: 8 }),
//!     time: None,
//!     time_zone: None,
//! };
//! let text = write_pieces(&split_format(r"jS \o\f F"), &moment, &mut English);
//! assert_eq!(text.unwrap(), "8th of July");
//! ```

mod calendar;
mod moment;
mod pieces;
mod words;
mod write;

pub use moment::{Moment, TimeZoneAtMoment};
pub use pieces::{Piece, split_format};
pub use words::{English, Words};
pub use write::{UnwritableSpecifier, write_pieces};
