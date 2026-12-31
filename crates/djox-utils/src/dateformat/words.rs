//! The words a date is written with: months, weekdays, "a.m.", "noon"...
//!
//! They go through a trait (like a Python `Protocol`), so this crate needs no
//! translation library: [`English`] keeps them as they are, and the Python
//! extension answers with Django's `gettext()`.

/// Where the words come from.
pub trait Words {
    /// `text` (in English) in the language wanted. `context` tells apart two
    /// uses of one English word, like `pgettext()`'s first argument.
    /// `&mut self` lets the answer change the object, to remember an error.
    fn translate(&mut self, context: Option<&str>, text: &str) -> String;

    /// Python's `str.title()`, for `"jan"` to `"Jan"`. A method with a body in
    /// a trait is a default: implementations may replace it.
    fn title(&mut self, word: &str) -> String {
        let mut titled = String::with_capacity(word.len());
        let mut inside_word = false;
        for character in word.chars() {
            if inside_word {
                titled.extend(character.to_lowercase());
            } else {
                titled.extend(character.to_uppercase());
            }
            inside_word = character.is_alphabetic();
        }
        titled
    }
}

/// The words as Django writes them in English. A `struct` without fields: it
/// only says which `translate()` to run.
pub struct English;

/// `impl Words for English`: English follows the `Words` protocol.
impl Words for English {
    fn translate(&mut self, _context: Option<&str>, text: &str) -> String {
        text.to_string()
    }
}
