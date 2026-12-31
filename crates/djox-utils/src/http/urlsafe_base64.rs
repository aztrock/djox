//! Bytes as base 64 text that fits in a URL: `-` and `_` instead of `+` and
//! `/`, and no `=` at the end.

// The `::` means the `base64` library, not a module of ours.
use ::base64::Engine as _; // brings the `encode` and `decode` methods into scope
use ::base64::alphabet::URL_SAFE;
use ::base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

use super::HttpError;

/// The library's encoder, set up as Django uses Python's.
const ENGINE: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::RequireNone)
        // Python ignores the unused bits of the last character.
        .with_decode_allow_trailing_bits(true),
);

/// `bytes` as URL-safe base 64. `&[u8]` is a borrowed run of bytes, like a `memoryview`.
pub fn urlsafe_base64_encode(bytes: &[u8]) -> String {
    ENGINE.encode(bytes)
}

/// The bytes written in `text`. The `=` padding may be there or not, and
/// `+` and `/` are accepted too, as in Django.
///
/// Stricter than Django with anything else (spaces, punctuation, extra `=`):
/// Python skips it, by rules that differ between its releases. The Python
/// extension hands such texts back to Python.
pub fn urlsafe_base64_decode(text: &str) -> Result<Vec<u8>, HttpError> {
    let mut data = text;
    // Padding completes the last group of four characters, with one or two `=`.
    if data.len().is_multiple_of(4) {
        data = data.strip_suffix('=').unwrap_or(data);
        data = data.strip_suffix('=').unwrap_or(data);
    }
    let data = data.replace('+', "-").replace('/', "_");
    // `map_err` swaps the library's error for ours.
    ENGINE.decode(data).map_err(|_| HttpError::NotBase64)
}

#[cfg(test)]
mod tests {
    use super::*;

    // URLSafeBase64Tests.test_roundtrip
    #[test]
    fn bytes_are_encoded_and_decoded() {
        let encoded = urlsafe_base64_encode(b"foo\xfb\xff");
        assert_eq!(encoded, "Zm9v-_8");
        assert_eq!(urlsafe_base64_decode(&encoded), Ok(b"foo\xfb\xff".to_vec()));
    }

    #[test]
    fn padding_and_the_standard_alphabet_are_accepted() {
        assert_eq!(urlsafe_base64_decode("+/8="), Ok(vec![0xfb, 0xff]));
        assert_eq!(urlsafe_base64_decode("AB"), Ok(vec![0]));
    }

    #[test]
    fn other_texts_are_errors() {
        for text in ["A", "A===", "!!", "AB=C", "Zm9v====", "é"] {
            assert_eq!(urlsafe_base64_decode(text), Err(HttpError::NotBase64), "{text:?}");
        }
    }
}
