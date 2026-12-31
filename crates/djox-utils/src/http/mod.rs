//! HTTP helpers: Django's `django/utils/http.py`, one job per file.
//!
//! | File                     | What it does                                        |
//! |--------------------------|-----------------------------------------------------|
//! | `date.rs`                | Writing and reading HTTP dates                      |
//! | `base36.rs`              | Numbers as base 36 text                             |
//! | `urlsafe_base64.rs`      | Bytes as base 64 text that fits in a URL            |
//! | `etag.rs`                | Reading and quoting ETags                           |
//! | `domain.rs`              | Whether a host matches an allowed pattern           |
//! | `redirect.rs`            | Making a path safe to redirect to                   |
//! | `content_disposition.rs` | The `Content-Disposition` header of a file download |
//! | `error.rs`               | [`HttpError`]: what can go wrong                    |
//!
//! Left in Django: `urlencode()` (it takes any Python object),
//! `parse_header_parameters()` (Python's `email` parser) and
//! `url_has_allowed_host_and_scheme()`. That last one is a security check built
//! on Python's `urlsplit()`, which changes between Python releases: a copy
//! could not promise the same answer as the Python that runs it.

mod base36;
mod content_disposition;
mod date;
mod domain;
mod error;
mod etag;
mod redirect;
mod urlsafe_base64;

// `pub use` offers these names from this module, like imports in an `__init__.py`.
pub use base36::{base36_to_int, int_to_base36};
pub use content_disposition::content_disposition_header;
pub use date::{DateFields, http_date, parse_http_date, read_http_date};
pub use domain::{is_same_domain, matches_lowercase_pattern};
pub use error::HttpError;
pub use etag::{is_quoted_etag, parse_etags, quote_etag};
pub use redirect::escape_leading_slashes;
pub use urlsafe_base64::{urlsafe_base64_decode, urlsafe_base64_encode};
