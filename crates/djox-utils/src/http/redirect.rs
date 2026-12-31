//! Making a path safe to redirect to.

use std::borrow::Cow;

/// A browser reads `"//example.com"` as another site, so the second slash of a
/// path that starts with two is written as `%2F`.
///
/// A `Cow` is "borrowed or owned": `url` itself when nothing changes, else a
/// new `String`.
pub fn escape_leading_slashes(url: &str) -> Cow<'_, str> {
    match url.strip_prefix("//") {
        Some(rest) => Cow::Owned(format!("/%2F{rest}")),
        None => Cow::Borrowed(url),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // EscapeLeadingSlashesTests.test
    #[test]
    fn two_leading_slashes_are_escaped() {
        assert_eq!(escape_leading_slashes("//example.com"), "/%2Fexample.com");
        assert_eq!(escape_leading_slashes("//"), "/%2F");
        assert_eq!(escape_leading_slashes("/a//b"), "/a//b");
    }
}
