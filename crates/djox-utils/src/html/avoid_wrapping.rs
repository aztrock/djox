//! Keeping a phrase on one line: Django's `avoid_wrapping()`.

/// Every space turned into a non-breaking space.
pub fn avoid_wrapping(value: &str) -> String {
    value.replace(' ', "\u{a0}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_spaces_change() {
        assert_eq!(avoid_wrapping("1 000 kg\tnet"), "1\u{a0}000\u{a0}kg\tnet");
    }
}
