//! Digits of other scripts, as ASCII digits.
//!
//! Python's `\d`, `int()` and `float()` accept the digits of every script
//! (`int("٣") == 3`), so Django does too. Turning them into ASCII digits first
//! keeps the rest of the code simple.

use std::borrow::Cow;

/// The "zero" of every script in Unicode 15.1.0, except ASCII's. Its digits 1 to
/// 9 are always the nine characters that follow.
#[rustfmt::skip] // keep it as a compact table
const ZEROS: [u32; 67] = [
    0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66,
    0xCE6, 0xD66, 0xDE6, 0xE50, 0xED0, 0xF20, 0x1040, 0x1090, 0x17E0, 0x1810,
    0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0,
    0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10, 0x104A0, 0x10D30, 0x11066, 0x110F0,
    0x11136, 0x111D0, 0x112F0, 0x11450, 0x114D0, 0x11650, 0x116C0, 0x11730, 0x118E0, 0x11950,
    0x11C50, 0x11D50, 0x11DA0, 0x11F50, 0x16A60, 0x16AC0, 0x16B50, 0x1D7CE, 0x1D7D8, 0x1D7E2,
    0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E4F0, 0x1E950, 0x1FBF0,
];

/// `text` with every digit written in ASCII: `"٣ days"` becomes `"3 days"`.
///
/// A `Cow` is "borrowed or owned": the same text when it is all ASCII already
/// (nearly always), so nothing is copied, or else a new `String`.
pub fn with_ascii_digits(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        return Cow::Borrowed(text);
    }
    let mut converted = String::with_capacity(text.len());
    for character in text.chars() {
        converted.push(ascii_digit(character).unwrap_or(character));
    }
    Cow::Owned(converted)
}

/// The ASCII digit with the same value, or `None` if `character` isn't a digit of another script.
fn ascii_digit(character: char) -> Option<char> {
    let code = character as u32;
    for zero in ZEROS {
        if (zero..zero + 10).contains(&code) {
            return char::from_digit(code - zero, 10);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_of_other_scripts_become_ascii() {
        assert_eq!(with_ascii_digits("٣ days, ०९:१५"), "3 days, 09:15");
    }

    #[test]
    fn other_characters_stay() {
        assert_eq!(with_ascii_digits("día ½ 3"), "día ½ 3");
    }
}
