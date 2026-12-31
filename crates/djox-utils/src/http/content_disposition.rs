//! The `Content-Disposition` header: whether a browser shows a file or saves
//! it, and under which name (RFC 6266).

/// `None` means no header is needed: the file is shown, and has no name.
pub fn content_disposition_header(as_attachment: bool, filename: Option<&str>) -> Option<String> {
    let disposition = if as_attachment { "attachment" } else { "inline" };
    let filename = filename.unwrap_or("");
    if filename.is_empty() {
        return as_attachment.then(|| disposition.to_string()); // `Some` if true
    }
    let file_part = if can_be_quoted(filename) {
        // A quoted string escapes its backslashes and quotes with a backslash.
        let escaped = filename.replace('\\', "\\\\").replace('"', "\\\"");
        format!("filename=\"{escaped}\"")
    } else {
        format!("filename*=utf-8''{}", percent_encode(filename))
    };
    Some(format!("{disposition}; {file_part}"))
}

/// Whether `filename` may go between quotes: ASCII, with no control characters
/// but the tab. Django's regular expression ends in `$`, which also allows one
/// final newline; so do we, to answer the same.
fn can_be_quoted(filename: &str) -> bool {
    let filename = filename.strip_suffix('\n').unwrap_or(filename);
    for byte in filename.bytes() {
        let printable = (b' '..=b'~').contains(&byte);
        if !printable && byte != b'\t' {
            return false;
        }
    }
    true
}

/// Python's `urllib.parse.quote()`: every byte that isn't safe in a URL as `%XX`.
fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"_.-~/".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    // ContentDispositionHeaderTests.test_basic
    #[test]
    fn the_header_is_built_from_the_file_name() {
        let cases = [
            (false, None, None),
            (false, Some("example"), Some(r#"inline; filename="example""#)),
            (true, None, Some("attachment")),
            (true, Some("example"), Some(r#"attachment; filename="example""#)),
            (
                true,
                Some(r#""example" file\name"#),
                Some(r#"attachment; filename="\"example\" file\\name""#),
            ),
            (
                true,
                Some("espécimen"),
                Some("attachment; filename*=utf-8''esp%C3%A9cimen"),
            ),
            (
                true,
                Some(r#""espécimen" filename"#),
                Some("attachment; filename*=utf-8''%22esp%C3%A9cimen%22%20filename"),
            ),
            (
                true,
                Some("some\nfile"),
                Some("attachment; filename*=utf-8''some%0Afile"),
            ),
        ];
        for (as_attachment, filename, expected) in cases {
            assert_eq!(content_disposition_header(as_attachment, filename).as_deref(), expected);
        }
    }
}
