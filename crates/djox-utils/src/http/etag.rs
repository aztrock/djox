//! ETags: the version tags of `If-None-Match` and `If-Match` headers (RFC 9110).

/// The quoted ETags of a header, or `["*"]` if it matches them all. What isn't
/// a valid ETag is left out.
///
/// The `&str`s returned are views into `etag_str`, not copies.
pub fn parse_etags(etag_str: &str) -> Vec<&str> {
    if strip_like_python(etag_str) == "*" {
        return vec!["*"];
    }
    let mut etags = Vec::new();
    for part in etag_str.split(',') {
        let etag = strip_like_python(part);
        if is_quoted_etag(etag) {
            etags.push(etag);
        }
    }
    etags
}

/// `etag_str` in quotes, unless it is a quoted ETag already.
pub fn quote_etag(etag_str: &str) -> String {
    if is_quoted_etag(etag_str) {
        etag_str.to_string()
    } else {
        format!("\"{etag_str}\"")
    }
}

/// Whether `text` is `"..."`, or `W/"..."` (a "weak" ETag), with no quote inside.
pub fn is_quoted_etag(text: &str) -> bool {
    let quoted = text.strip_prefix("W/").unwrap_or(text);
    // `and_then` runs the second step only if the first gave a value.
    let inside = quoted.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
    match inside {
        Some(inside) => !inside.contains('"'),
        None => false,
    }
}

/// Python's `str.strip()`. It counts four control characters as spaces that
/// Rust's `trim()` doesn't (the "separators", `\x1c` to `\x1f`).
fn strip_like_python(text: &str) -> &str {
    text.trim_matches(|character: char| character.is_whitespace() || ('\x1c'..='\x1f').contains(&character))
}

#[cfg(test)]
mod tests {
    use super::*;

    // ETagProcessingTests.test_parsing
    #[test]
    fn a_list_of_etags_is_split_and_checked() {
        let header = r#""" ,  "etag", "e\\tag", W/"weak""#;
        assert_eq!(
            parse_etags(header),
            [r#""""#, r#""etag""#, r#""e\\tag""#, r#"W/"weak""#]
        );
        assert_eq!(parse_etags("*"), ["*"]);
        assert_eq!(parse_etags(r#""etag", "e\"t\"ag""#), [r#""etag""#]);
    }

    // ETagProcessingTests.test_quoting
    #[test]
    fn an_etag_is_quoted_once() {
        assert_eq!(quote_etag("etag"), r#""etag""#);
        assert_eq!(quote_etag(r#""etag""#), r#""etag""#);
        assert_eq!(quote_etag(r#"W/"etag""#), r#"W/"etag""#);
        assert_eq!(quote_etag("\""), "\"\"\"");
    }
}
