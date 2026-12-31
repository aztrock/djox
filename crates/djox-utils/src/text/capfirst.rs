//! The first letter in upper case: Django's `capfirst()`.

/// `"django"` to `"Django"`. The other characters stay as they are.
pub fn capfirst(text: &str) -> String {
    let mut characters = text.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    // One character may become several (`ß` is `SS`), so `to_uppercase()`
    // gives a sequence, which `collect()` joins.
    let mut capitalized: String = first.to_uppercase().collect();
    capitalized.push_str(characters.as_str()); // what is left after the first
    capitalized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_character_changes() {
        assert_eq!(capfirst("hello World"), "Hello World");
        assert_eq!(capfirst("ñandú"), "Ñandú");
        assert_eq!(capfirst("ß"), "SS");
        assert_eq!(capfirst(""), "");
    }
}
