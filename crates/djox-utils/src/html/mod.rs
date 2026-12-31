//! HTML helpers: part of Django's `django/utils/html.py`, one job per file.
//!
//! | File                      | What it does                                  |
//! |---------------------------|-----------------------------------------------|
//! | `escape.rs`               | Text made safe to put in HTML                 |
//! | `escapejs.rs`             | Text made safe to put in a JavaScript string  |
//! | `linebreaks.rs`           | Newlines as `<p>` and `<br>`                  |
//! | `avoid_wrapping.rs`       | Spaces a browser won't break a line at        |
//! | `spaces_between_tags.rs`  | Removing the spaces between two tags          |
//!
//! Left in Django: `strip_tags()` and `urlize()` (Python's `HTMLParser` and
//! `urllib`), and `json_script()` and `format_html()` (any Python object).

mod avoid_wrapping;
mod escape;
mod escapejs;
mod linebreaks;
mod spaces_between_tags;

pub use avoid_wrapping::avoid_wrapping;
pub use escape::escape;
pub use escapejs::escapejs;
pub use linebreaks::linebreaks;
pub use spaces_between_tags::strip_spaces_between_tags;
