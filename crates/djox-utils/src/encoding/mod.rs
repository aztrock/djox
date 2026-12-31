//! The URL helpers of Django's `django/utils/encoding.py`, one job per file.
//!
//! | File            | What it does                                       |
//! |-----------------|----------------------------------------------------|
//! | `quote.rs`      | Text as percent codes: `"é"` to `"%C3%A9"`         |
//! | `uri_to_iri.rs` | Percent codes back to text, where that is safe     |
//!
//! Left in Django: `force_str()`, `force_bytes()`, `smart_str()`,
//! `smart_bytes()` and `punycode()`. They are about what kind of Python object
//! arrives, and there is no text work to speed up.

mod quote;
mod uri_to_iri;

// `pub use` offers these names from this module, like imports in an `__init__.py`.
pub use quote::{escape_uri_path, filepath_to_uri, iri_to_uri};
pub use uri_to_iri::{repercent_broken_unicode, uri_to_iri};
