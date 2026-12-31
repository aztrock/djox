//! Percent codes: each byte of a text that isn't safe in a URL becomes `%` and
//! its two hex digits, like Python's `urllib.parse.quote()`.

/// What `iri_to_uri()` leaves alone: RFC 3986's reserved characters and `%`.
pub(super) const IRI_SAFE: &[u8] = b"/#%[]=:;$&()+,!?*@'~";

/// A text (an IRI, which may have any character) as ASCII only.
pub fn iri_to_uri(iri: &str) -> String {
    quote(iri, IRI_SAFE)
}

/// The path of a URL, with `;`, `=`, `?` and `#` quoted too.
pub fn escape_uri_path(path: &str) -> String {
    quote(path, b"/:@&+$,-_.!~*'()")
}

/// A file path as part of a URL, with `/` for Windows' `\`.
pub fn filepath_to_uri(path: &str) -> String {
    quote(&path.replace('\\', "/"), b"/~!*()'")
}

/// Every byte that is not a letter, a digit, one of `_.-~` or in `safe`
/// becomes a percent code. `b"..."` and `&[u8]` are Rust's `bytes`.
fn quote(text: &str, safe: &[u8]) -> String {
    let mut quoted = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"_.-~".contains(&byte) || safe.contains(&byte) {
            quoted.push(char::from(byte));
        } else {
            push_percent_code(&mut quoted, byte);
        }
    }
    quoted
}

/// Adds `%` and the byte's two hex digits, in capitals.
pub(super) fn push_percent_code(text: &mut String, byte: u8) {
    const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    text.push('%');
    text.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
    text.push(char::from(HEX_DIGITS[usize::from(byte & 15)]));
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_encoding.TestRFC3987IEncodingUtils.test_filepath_to_uri
    #[test]
    fn django_test_filepath_to_uri() {
        assert_eq!(
            filepath_to_uri("upload\\чубака.mp4"),
            "upload/%D1%87%D1%83%D0%B1%D0%B0%D0%BA%D0%B0.mp4"
        );
        assert_eq!(filepath_to_uri("upload\\test.png"), "upload/test.png");
    }

    // utils_tests.test_encoding.TestRFC3987IEncodingUtils.test_iri_to_uri
    #[test]
    fn django_test_iri_to_uri() {
        for (iri, uri) in [
            ("red%09rosé#red", "red%09ros%C3%A9#red"),
            ("/blog/for/Jürgen Münster/", "/blog/for/J%C3%BCrgen%20M%C3%BCnster/"),
            ("locations/Paris+%26+Orl%C3%A9ans", "locations/Paris+%26+Orl%C3%A9ans"),
            ("%&", "%&"),
            ("red&♥ros%#red", "red&%E2%99%A5ros%#red"),
        ] {
            assert_eq!(iri_to_uri(iri), uri);
            assert_eq!(iri_to_uri(&iri_to_uri(iri)), uri);
        }
    }

    // utils_tests.test_encoding.TestRFC3987IEncodingUtils.test_escape_uri_path
    #[test]
    fn django_test_escape_uri_path() {
        assert_eq!(
            escape_uri_path("/;some/=awful/?path/:with/@lots/&of/+awful/chars"),
            "/%3Bsome/%3Dawful/%3Fpath/:with/@lots/&of/+awful/chars"
        );
        assert_eq!(escape_uri_path("/foo#bar"), "/foo%23bar");
        assert_eq!(escape_uri_path("/foo?bar"), "/foo%3Fbar");
    }
}
