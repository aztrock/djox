//! Writing a number with its separators: the text half of Django's
//! `django.utils.numberformat.format()`.
//!
//! The number arrives as text (`"-1234.5"`), so any kind of number works.
//! Django's settings arrive in [`NumberFormat`]; nothing is read from anywhere.

/// How to write a number.
#[derive(Debug, Clone, Copy)] // written for us: a debug print, `.clone()` and plain copies
pub struct NumberFormat<'a> {
    /// What goes between the whole part and the decimals.
    pub decimal_separator: &'a str,
    /// How many decimals to show. `None` shows the ones the number has.
    pub decimal_positions: Option<usize>,
    /// The sizes of the digit groups, from the right. `[3, 0]` is "threes all
    /// the way" (a 0 repeats the size before it). Empty means no grouping.
    pub grouping: &'a [usize],
    /// What goes between two groups.
    pub thousand_separator: &'a str,
}

/// The number in `number_text`, written as `format` says. `None` if the text
/// is empty or has more than one `.`.
pub fn format_number(number_text: &str, format: &NumberFormat) -> Option<String> {
    let (sign, unsigned) = match number_text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", number_text),
    };
    if number_text.is_empty() {
        return None;
    }
    let (whole_part, decimals) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if decimals.contains('.') {
        return None;
    }

    let mut written = String::from(sign);
    if format.grouping.is_empty() {
        written.push_str(whole_part);
    } else {
        written.push_str(&group_digits(whole_part, format));
    }

    // With a set number of decimals, cut the extra ones or fill with zeros.
    let wanted = format.decimal_positions.unwrap_or_else(|| decimals.chars().count());
    if wanted > 0 && (!decimals.is_empty() || format.decimal_positions.is_some()) {
        written.push_str(format.decimal_separator);
        let mut count = 0;
        for digit in decimals.chars().take(wanted) {
            written.push(digit);
            count += 1;
        }
        for _ in count..wanted {
            written.push('0');
        }
    }
    Some(written)
}

/// The digits of the whole part with a separator between groups, counting from
/// the right.
fn group_digits(whole_part: &str, format: &NumberFormat) -> String {
    let mut next_sizes = format.grouping.iter();
    let mut group_size = next_sizes.next().copied().unwrap_or(0);
    // The groups from right to left.
    let mut groups = Vec::new();
    let mut rest = whole_part;
    loop {
        // Where the group of `group_size` characters at the end of `rest` starts.
        // `None` when there is no more than one group left (or the size is 0).
        let start = match group_size {
            0 => None,
            size => rest.char_indices().rev().nth(size - 1).map(|(position, _)| position),
        };
        let Some(start) = start.filter(|position| *position > 0) else {
            groups.push(rest);
            break;
        };
        groups.push(&rest[start..]);
        rest = &rest[..start];
        // A size of 0 means: keep the one before.
        if let Some(&size) = next_sizes.next()
            && size != 0
        {
            group_size = size;
        }
    }
    groups.reverse();
    groups.join(format.thousand_separator)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nformat(number_text: &str, decimal_positions: Option<usize>, grouping: &[usize], thousands: &str) -> String {
        let format = NumberFormat {
            decimal_separator: ".",
            decimal_positions,
            grouping,
            thousand_separator: thousands,
        };
        format_number(number_text, &format).unwrap()
    }

    // utils_tests.test_numberformat.TestNumberFormat.test_format_number and
    // test_format_string
    #[test]
    fn django_test_format_string() {
        assert_eq!(nformat("1234", None, &[], ""), "1234");
        assert_eq!(nformat("1234.2", None, &[], ""), "1234.2");
        assert_eq!(nformat("1234", Some(2), &[], ""), "1234.00");
        assert_eq!(nformat("1234", None, &[2, 0], ","), "12,34");
        assert_eq!(nformat("-1234.33", Some(1), &[], ""), "-1234.3");
        assert_eq!(nformat("10000", None, &[3, 0], "comma"), "10comma000");
    }

    // utils_tests.test_numberformat.TestNumberFormat.test_float_numbers (the
    // cases whose text has no exponent)
    #[test]
    fn django_test_float_numbers() {
        assert_eq!(nformat("3.0", None, &[], ""), "3.0");
        assert_eq!(
            nformat("10000000000000000", Some(2), &[3, 0], ","),
            "10,000,000,000,000,000.00"
        );
    }

    #[test]
    fn group_sizes_can_differ_like_in_indian_numbers() {
        assert_eq!(nformat("-123456789.5", None, &[3, 2, 0], ","), "-12,34,56,789.5");
        assert_eq!(nformat("1234567", None, &[0], ","), "1234567");
        assert_eq!(nformat("1234567", None, &[2], "<>"), "1<>23<>45<>67");
    }

    #[test]
    fn a_text_that_is_not_a_number_is_refused() {
        let format = NumberFormat {
            decimal_separator: ",",
            decimal_positions: None,
            grouping: &[],
            thousand_separator: "",
        };
        assert_eq!(format_number("1.2.3", &format), None);
        assert_eq!(format_number("", &format), None);
    }
}
