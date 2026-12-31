//! Removing the spaces between two tags: Django's
//! `strip_spaces_between_tags()`.

use crate::python_text::is_python_space;

/// Removes the spaces between a `>` and the next `<`.
pub fn strip_spaces_between_tags(value: &str) -> String {
    let mut stripped = String::with_capacity(value.len());
    // Where the part of `value` not copied yet starts.
    let mut copied_up_to = 0;
    // Django's `re.sub(r">\s+<", "><", value)`: look after each `>`.
    for (position, _) in value.match_indices('>') {
        let after_tag = position + 1;
        let rest = &value[after_tag..];
        let next = rest.trim_start_matches(is_python_space);
        if next.len() < rest.len() && next.starts_with('<') {
            stripped.push_str(&value[copied_up_to..after_tag]);
            copied_up_to = value.len() - next.len();
        }
    }
    stripped.push_str(&value[copied_up_to..]);
    stripped
}

#[cfg(test)]
mod tests {
    use super::*;

    // utils_tests.test_html.TestUtilsHtml.test_strip_spaces_between_tags
    #[test]
    fn django_test_strip_spaces_between_tags() {
        for value in [" <adf>", "<adf> ", " </adf> ", " <f> x</f>"] {
            assert_eq!(strip_spaces_between_tags(value), value);
        }
        let items = [
            ("<d> </d>", "<d></d>"),
            ("<p>hello </p>\n<p> world</p>", "<p>hello </p><p> world</p>"),
            ("\n<p>\t</p>\n<p> </p>\n", "\n<p></p><p></p>\n"),
        ];
        for (value, output) in items {
            assert_eq!(strip_spaces_between_tags(value), output);
        }
    }
}
