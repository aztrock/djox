//! Text helpers: part of Django's `django/utils/text.py`, one job per file.
//!
//! | File                | What it does                                       |
//! |---------------------|----------------------------------------------------|
//! | `capfirst.rs`       | The first letter in upper case                     |
//! | `newlines.rs`       | `\r\n` and `\r` as `\n`                            |
//! | `phone.rs`          | The letters of a phone number as digits            |
//! | `camel_case.rs`     | `"CamelCase"` to `"camel case"`                    |
//! | `wrap.rs`           | Breaking long lines between words                  |
//! | `filename.rs`       | A text made into a safe file name                  |
//! | `slugify.rs`        | A text made into a part of a URL                   |
//! | `smart_split.rs`    | Splitting at spaces, keeping quoted phrases whole  |
//! | `string_literal.rs` | A quoted string to its text                        |
//! | `truncate.rs`       | Cutting plain text after some characters or words  |
//!
//! Python's ideas of "a letter or a number" and of a "combining" accent change
//! with its Unicode version, so the functions that need them take them as a
//! function: `djox.utils` passes the running Python's.
//!
//! Left in Django: truncating HTML (Python's `HTMLParser`), `get_text_list()`
//! (translations) and the gzip helpers.

mod camel_case;
mod capfirst;
mod filename;
mod newlines;
mod phone;
mod slugify;
mod smart_split;
mod string_literal;
mod truncate;
mod wrap;

pub use camel_case::{camel_case_to_spaces, space_before_capitals};
pub use capfirst::capfirst;
pub use filename::get_valid_filename;
pub use newlines::normalize_newlines;
pub use phone::{letters_to_digits, phone2numeric};
pub use slugify::slugify;
pub use smart_split::smart_split;
pub use string_literal::unescape_string_literal;
pub use truncate::{add_truncation_text, first_words, kept_chars, truncate_chars, truncate_words};
pub use wrap::wrap;
