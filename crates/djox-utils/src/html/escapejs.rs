//! Text made safe to put inside a JavaScript string: Django's `escapejs()`.

/// Characters with a meaning in JavaScript or HTML, written as `\u003C`.
///
/// Django 6.x also writes the control characters from 127 to 159 that way, and
/// Django 5.2 doesn't: `high_control_characters` picks which one.
pub fn escapejs(value: &str, high_control_characters: bool) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        let needs_escape = match character {
            '\\' | '\'' | '"' | '>' | '<' | '&' | '=' | '-' | ';' | '`' => true,
            '\u{2028}' | '\u{2029}' => true, // line ends to JavaScript
            '\0'..='\x1f' => true,
            '\x7f'..='\u{9f}' => high_control_characters,
            _ => false,
        };
        if needs_escape {
            // Four hexadecimal digits, like Python's `"\\u%04X" % ord(character)`.
            escaped.push_str(&format!("\\u{:04X}", u32::from(character)));
        } else {
            escaped.push(character);
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_html.TestUtilsHtml.test_escapejs
    #[test]
    fn django_test_escapejs() {
        let items = [
            (
                "\"double quotes\" and 'single quotes'",
                r"\u0022double quotes\u0022 and \u0027single quotes\u0027",
            ),
            (r"\ : backslashes, too", r"\u005C : backslashes, too"),
            (
                "and lots of whitespace: \r\n\t\x0b\x0c\x08",
                r"and lots of whitespace: \u000D\u000A\u0009\u000B\u000C\u0008",
            ),
            (
                "<script>and this</script>",
                r"\u003Cscript\u003Eand this\u003C/script\u003E",
            ),
            (
                "paragraph separator:\u{2029}and line separator:\u{2028}",
                r"paragraph separator:\u2029and line separator:\u2028",
            ),
            ("`", r"\u0060"),
        ];
        for (value, output) in items {
            assert_eq!(escapejs(value, false), output);
        }
    }

    #[test]
    fn high_control_characters_are_escaped_only_when_asked() {
        assert_eq!(escapejs("\x7f\u{9f}\u{a0}", false), "\x7f\u{9f}\u{a0}");
        assert_eq!(escapejs("\x7f\u{9f}\u{a0}", true), "\\u007F\\u009F\u{a0}");
    }
}
