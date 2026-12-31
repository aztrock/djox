//! The letters of a phone number as digits: Django's `phone2numeric()`.

/// `"0800 flowers"` to `"0800 3569377"`, lowercasing everything first.
pub fn phone2numeric(phone: &str) -> String {
    letters_to_digits(&phone.to_lowercase())
}

/// The same, for a text that is lowercase already: each letter from `a` to
/// `z` becomes the digit of its key on a phone.
pub fn letters_to_digits(lowercase_phone: &str) -> String {
    let mut number = String::with_capacity(lowercase_phone.len());
    for character in lowercase_phone.chars() {
        let digit = match character {
            'a'..='c' => '2',
            'd'..='f' => '3',
            'g'..='i' => '4',
            'j'..='l' => '5',
            'm'..='o' => '6',
            'p'..='s' => '7',
            't'..='v' => '8',
            'w'..='z' => '9',
            _ => character,
        };
        number.push(digit);
    }
    number
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_text.TestUtilsText.test_phone2numeric
    #[test]
    fn django_test_phone2numeric() {
        assert_eq!(phone2numeric("0800 flowers"), "0800 3569377");
    }

    #[test]
    fn every_letter_has_its_key() {
        assert_eq!(
            phone2numeric("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            "22233344455566677778889999"
        );
    }
}
