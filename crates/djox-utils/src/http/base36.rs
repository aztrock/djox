//! Numbers as base 36 text (`0-9` and `a-z`), for compact URLs.

use super::HttpError;
use crate::digits::with_ascii_digits;

const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
/// Enough for any 64-bit number. Longer texts would only waste the server's time.
const LONGEST_TEXT: usize = 13;

/// The number written in `text`, read like Python's `int(text, 36)`: spaces
/// around it, a sign and single underscores between digits are allowed.
///
/// 13 digits can pass 64 bits, so the answer has 128.
pub fn base36_to_int(text: &str) -> Result<i128, HttpError> {
    if text.chars().count() > LONGEST_TEXT {
        return Err(HttpError::Base36TooLarge);
    }
    let text = with_ascii_digits(text);
    let mut digits = text.trim();
    let mut sign = 1;
    if let Some(after_sign) = digits.strip_prefix('-') {
        sign = -1;
        digits = after_sign;
    } else if let Some(after_sign) = digits.strip_prefix('+') {
        digits = after_sign;
    }
    let mut number = 0;
    // True at the start and after a `_`, where only a digit may come.
    let mut needs_digit = true;
    for character in digits.chars() {
        if character == '_' && !needs_digit {
            needs_digit = true;
            continue;
        }
        let digit = character.to_digit(36).ok_or(HttpError::NotBase36)?;
        number = number * 36 + i128::from(digit);
        needs_digit = false;
    }
    if needs_digit {
        return Err(HttpError::NotBase36);
    }
    Ok(sign * number)
}

/// `number` in base 36: `42` is `"16"`. There are no negative numbers here
/// (`u128` is an unsigned integer of 128 bits).
pub fn int_to_base36(number: u128) -> String {
    let mut rest = number;
    let mut reversed = Vec::new();
    loop {
        reversed.push(DIGITS[(rest % 36) as usize]);
        rest /= 36;
        if rest == 0 {
            break;
        }
    }
    let mut text = String::with_capacity(reversed.len());
    for digit in reversed.iter().rev() {
        text.push(char::from(*digit));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    // Base36IntTests.test_roundtrip, test_values
    #[test]
    fn numbers_go_to_base36_and_back() {
        for (number, text) in [(0, "0"), (1, "1"), (42, "16"), (818_469_960, "django")] {
            assert_eq!(int_to_base36(number), text);
            assert_eq!(base36_to_int(text), Ok(number as i128));
        }
    }

    // Base36IntTests.test_invalid_literal, test_input_too_large
    #[test]
    fn bad_texts_are_errors() {
        for text in ["#", " ", "", "_1", "1__0", "\x1c1", "é"] {
            assert_eq!(base36_to_int(text), Err(HttpError::NotBase36), "{text:?}");
        }
        assert_eq!(base36_to_int(&"1".repeat(14)), Err(HttpError::Base36TooLarge));
    }

    // Not in Django's tests: what Python's `int()` also reads.
    #[test]
    fn spaces_signs_and_underscores_are_read_like_python() {
        assert_eq!(base36_to_int(" +1_0\n"), Ok(36));
        assert_eq!(base36_to_int("-z"), Ok(-35));
        assert_eq!(base36_to_int("١"), Ok(1));
    }
}
