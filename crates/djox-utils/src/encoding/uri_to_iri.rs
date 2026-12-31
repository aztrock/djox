//! The way back: percent codes to the characters they stand for, keeping the
//! ones that would change what the URL means (`%2F`, `%25`, `%20`...).

use super::quote::push_percent_code;

/// Django's `uri_to_iri()`: RFC 3987, section 3.2. It takes bytes, as Django's
/// works on the UTF-8 bytes of the URI.
pub fn uri_to_iri(uri: &[u8]) -> String {
    let mut decoded = Vec::with_capacity(uri.len());
    // The parts between the `%`s. The first one has no `%` before it.
    let mut parts = uri.split(|&byte| byte == b'%');
    decoded.extend_from_slice(parts.next().unwrap_or_default());
    for part in parts {
        // `[first, second, rest @ ..]` matches a part with two bytes or more.
        if let [first, second, rest @ ..] = part
            && let Some(byte) = decoded_byte(*first, *second)
        {
            decoded.push(byte);
            decoded.extend_from_slice(rest);
        } else {
            decoded.push(b'%');
            decoded.extend_from_slice(part);
        }
    }
    repercent_broken_unicode(&decoded)
}

/// The byte written as two hex digits, if Django decodes it: letters, `-._~`,
/// and everything from 128 on (the bytes of characters outside ASCII).
fn decoded_byte(first: u8, second: u8) -> Option<u8> {
    // `to_digit` answers `None` for what isn't a hex digit.
    let high = char::from(first).to_digit(16)?;
    let low = char::from(second).to_digit(16)?;
    let byte = (high * 16 + low) as u8;
    // Django's list of ASCII characters has no digits, and neither has this.
    let is_decoded = byte >= 128 || byte.is_ascii_alphabetic() || b"-._~".contains(&byte);
    if is_decoded { Some(byte) } else { None }
}

/// The bytes as text, with those that are not valid UTF-8 as percent codes.
/// Django returns `bytes`; a `String` also says that it is valid UTF-8.
pub fn repercent_broken_unicode(path: &[u8]) -> String {
    let mut text = String::with_capacity(path.len());
    // `utf8_chunks()` gives each run of valid text and the broken bytes after it.
    for chunk in path.utf8_chunks() {
        text.push_str(chunk.valid());
        for &byte in chunk.invalid() {
            push_percent_code(&mut text, byte);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::iri_to_uri;

    fn to_iri(uri: &str) -> String {
        uri_to_iri(uri.as_bytes())
    }

    // utils_tests.test_encoding.TestRFC3987IEncodingUtils.test_uri_to_iri
    #[test]
    fn django_test_uri_to_iri() {
        for (uri, iri) in [
            ("/%e2%89%Ab%E2%99%a5%E2%89%aB/", "/≫♥≫/"),
            ("/%E2%99%A5%E2%99%A5/?utf8=%E2%9C%93", "/♥♥/?utf8=✓"),
            ("/%41%5a%6B/", "/AZk/"),
            ("/%25%20%02%41%7b/", "/%25%20%02A%7b/"),
            ("/%AAd%AAj%AAa%AAn%AAg%AAo%AA/", "/%AAd%AAj%AAa%AAn%AAg%AAo%AA/"),
            ("/%E2%99%A5%E2%E2%99%A5/", "/♥%E2♥/"),
            ("/%E2%99%A5%E2%99%E2%99%A5/", "/♥%E2%99♥/"),
            ("/%E2%E2%99%A5%E2%99%A5%99/", "/%E2♥♥%99/"),
            (
                "/%E2%99%A5%E2%99%A5/?utf8=%9C%93%E2%9C%93%9C%93",
                "/♥♥/?utf8=%9C%93✓%9C%93",
            ),
        ] {
            assert_eq!(to_iri(uri), iri);
            assert_eq!(to_iri(&to_iri(uri)), iri);
        }
    }

    // utils_tests.test_encoding.TestRFC3987IEncodingUtils.test_complementarity
    #[test]
    fn django_test_complementarity() {
        for (uri, iri) in [
            (
                "/blog/for/J%C3%BCrgen%20M%C3%BCnster/",
                "/blog/for/J\u{fc}rgen%20M\u{fc}nster/",
            ),
            ("%&", "%&"),
            ("red&%E2%99%A5ros%#red", "red&♥ros%#red"),
            ("/%25%20%02%7b/", "/%25%20%02%7b/"),
            ("/%E2%E2%99%A5%E2%99%A5%99/", "/%E2♥♥%99/"),
        ] {
            assert_eq!(iri_to_uri(&to_iri(uri)), uri);
            assert_eq!(to_iri(&iri_to_uri(iri)), iri);
        }
    }

    // utils_tests.test_encoding.TestEncodingUtils.test_repercent_broken_unicode_recursion_error
    // and test_repercent_broken_unicode_small_fragments
    #[test]
    fn django_test_repercent_broken_unicode() {
        assert_eq!(repercent_broken_unicode(&[0xfc; 2000]), "%FC".repeat(2000));
        assert_eq!(
            repercent_broken_unicode(b"test\xfctest\xfctest\xfc"),
            "test%FCtest%FCtest%FC"
        );
    }

    #[test]
    fn a_digit_written_as_percent_stays() {
        // Django leaves `%30` to `%39` (the digits) as they are.
        assert_eq!(to_iri("%30%2D%"), "%30-%");
    }
}
