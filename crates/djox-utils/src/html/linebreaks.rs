//! Newlines as HTML: Django's `linebreaks()`.

use super::escape;
use crate::text::normalize_newlines;

/// Wraps each paragraph (text between empty lines) in `<p>`, and turns the
/// other newlines into `<br>`. With `autoescape`, the text is escaped too.
pub fn linebreaks(value: &str, autoescape: bool) -> String {
    let value = normalize_newlines(value);
    // Django's `re.split("\n{2,}", value)`: two or more newlines end a paragraph.
    let mut paragraphs = Vec::new();
    let mut rest = value.as_str();
    while let Some(end) = rest.find("\n\n") {
        paragraphs.push(&rest[..end]);
        rest = rest[end..].trim_start_matches('\n');
    }
    paragraphs.push(rest);

    let mut html = String::new();
    for (number, paragraph) in paragraphs.iter().enumerate() {
        if number > 0 {
            html.push_str("\n\n");
        }
        let text = if autoescape {
            escape(paragraph)
        } else {
            paragraph.to_string()
        };
        html.push_str("<p>");
        html.push_str(&text.replace('\n', "<br>"));
        html.push_str("</p>");
    }
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_html.TestUtilsHtml.test_linebreaks
    #[test]
    fn django_test_linebreaks() {
        let items = [
            (
                "para1\n\npara2\r\rpara3",
                "<p>para1</p>\n\n<p>para2</p>\n\n<p>para3</p>",
            ),
            (
                "para1\nsub1\rsub2\n\npara2",
                "<p>para1<br>sub1<br>sub2</p>\n\n<p>para2</p>",
            ),
            (
                "para1\r\n\r\npara2\rsub1\r\rpara4",
                "<p>para1</p>\n\n<p>para2<br>sub1</p>\n\n<p>para4</p>",
            ),
            ("para1\tmore\n\npara2", "<p>para1\tmore</p>\n\n<p>para2</p>"),
        ];
        for (value, output) in items {
            assert_eq!(linebreaks(value, false), output);
        }
    }

    #[test]
    fn empty_paragraphs_and_escaping() {
        assert_eq!(linebreaks("", false), "<p></p>");
        assert_eq!(
            linebreaks("\n\n\n<a>\n\n", true),
            "<p></p>\n\n<p>&lt;a&gt;</p>\n\n<p></p>"
        );
    }
}
