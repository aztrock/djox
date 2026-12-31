//! HTTP dates, like `"Sun, 06 Nov 1994 08:49:37 GMT"` (RFC 9110, section 5.6.7).
//!
//! Times are seconds since 1970-01-01 in UTC, like Python's `time.time()`.
//! Reading is split in two steps, the text ([`read_http_date`]) and then the
//! time ([`DateFields::timestamp`]), because a two-digit year needs to know
//! the current one.

use std::time::{SystemTime, UNIX_EPOCH};

use super::HttpError;

const SECONDS_PER_DAY: i64 = 86_400;
/// The first second of year 1 and the last of year 9999: Python's limits.
const FIRST_SECOND: f64 = -62_135_596_800.0;
const LAST_SECOND: f64 = 253_402_300_799.0;
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// `epoch_seconds` as an HTTP date. A fraction of a second is dropped, after
/// rounding to microseconds as Python does.
pub fn http_date(epoch_seconds: f64) -> Result<String, HttpError> {
    let mut whole_seconds = epoch_seconds.trunc();
    let microseconds = ((epoch_seconds - whole_seconds) * 1e6).round_ties_even();
    if microseconds >= 1e6 {
        whole_seconds += 1.0;
    } else if microseconds < 0.0 {
        whole_seconds -= 1.0;
    }
    // `..=` includes the last value. "Not a number" is in no range.
    if !(FIRST_SECOND..=LAST_SECOND).contains(&whole_seconds) {
        return Err(HttpError::TimestampOutOfRange);
    }
    let seconds = whole_seconds as i64;

    // `div_euclid` and `rem_euclid` round down, like Python's `//` and `%`.
    let days = seconds.div_euclid(SECONDS_PER_DAY);
    let clock = seconds.rem_euclid(SECONDS_PER_DAY);
    let (year, month, day) = date_of_day(days);
    // Day 0, 1970-01-01, was a Thursday.
    let weekday = WEEKDAYS[(days + 4).rem_euclid(7) as usize];
    let month = MONTHS[(month - 1) as usize];
    let (hour, minute, second) = (clock / 3600, clock / 60 % 60, clock % 60);
    Ok(format!(
        "{weekday}, {day:02} {month} {year:04} {hour:02}:{minute:02}:{second:02} GMT"
    ))
}

/// The time written in `date`, in any of the three formats HTTP allows.
pub fn parse_http_date(date: &str) -> Result<i64, HttpError> {
    // `ok_or` turns a `None` into an error; `?` returns that error now.
    let fields = read_http_date(date, is_word_character).ok_or(HttpError::NotAnHttpDate)?;
    fields.timestamp(current_year()).ok_or(HttpError::InvalidDate)
}

/// What Python's `\w` matches. Rust also counts some accent marks, which only
/// matters for the weekday's name: it is never checked.
fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn current_year() -> i64 {
    // A clock set before 1970 counts as 1970.
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let (year, _month, _day) = date_of_day(since_1970.as_secs() as i64 / SECONDS_PER_DAY);
    year
}

/// The numbers written in an HTTP date, not yet checked.
pub struct DateFields {
    /// As written: a year under 100 still needs its century.
    pub year: i64,
    /// From 1, or `None` if the three letters aren't a month.
    month: Option<i64>,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
}

impl DateFields {
    /// The seconds since 1970, or `None` if there is no such date or time.
    /// `current_year` is only used when `year` is under 100.
    pub fn timestamp(&self, current_year: i64) -> Option<i64> {
        let mut year = self.year;
        if year < 100 {
            let century = current_year - current_year % 100;
            if year - current_year % 100 > 50 {
                // More than 50 years ahead means the past century (RFC 9110).
                year += century - 100;
            } else {
                year += century;
            }
        }
        let month = self.month?;
        let exists = (1..=9999).contains(&year)
            && self.day >= 1
            && self.day <= days_in_month(year, month)
            && self.hour < 24
            && self.minute < 60
            && self.second < 60;
        if !exists {
            return None;
        }
        let days = day_of_date(year, month, self.day);
        Some(days * SECONDS_PER_DAY + self.hour * 3600 + self.minute * 60 + self.second)
    }
}

/// Splits `date` into its numbers, or `None` if it has none of the three shapes.
///
/// `is_word_character` says what may spell a weekday or a month. It is a
/// function passed in (`impl Fn`, like a `Callable`), so the Python extension
/// can answer exactly as the running Python does.
pub fn read_http_date(date: &str, is_word_character: impl Fn(char) -> bool) -> Option<DateFields> {
    // `or_else` tries the next format when the one before gave `None`.
    read_rfc1123(date, &is_word_character)
        .or_else(|| read_rfc850(date, &is_word_character))
        .or_else(|| read_asctime(date, &is_word_character))
}

/// `"Sun, 06 Nov 1994 08:49:37 GMT"`, the format in use today.
fn read_rfc1123(date: &str, is_word_character: &impl Fn(char) -> bool) -> Option<DateFields> {
    let mut reader = Reader { rest: date };
    reader.word(3, 3, is_word_character)?;
    reader.text(", ")?;
    let day = reader.number(2)?;
    reader.text(" ")?;
    let month = reader.word(3, 3, is_word_character)?;
    reader.text(" ")?;
    let year = reader.number(4)?;
    reader.text(" ")?;
    let (hour, minute, second) = reader.clock()?;
    reader.text(" GMT")?;
    reader.end()?;
    let month = month_number(month);
    Some(DateFields {
        year,
        month,
        day,
        hour,
        minute,
        second,
    })
}

/// `"Sunday, 06-Nov-94 08:49:37 GMT"`, obsolete.
fn read_rfc850(date: &str, is_word_character: &impl Fn(char) -> bool) -> Option<DateFields> {
    let mut reader = Reader { rest: date };
    reader.word(6, 9, is_word_character)?;
    reader.text(", ")?;
    let day = reader.number(2)?;
    reader.text("-")?;
    let month = reader.word(3, 3, is_word_character)?;
    reader.text("-")?;
    let year = reader.number(2)?;
    reader.text(" ")?;
    let (hour, minute, second) = reader.clock()?;
    reader.text(" GMT")?;
    reader.end()?;
    let month = month_number(month);
    Some(DateFields {
        year,
        month,
        day,
        hour,
        minute,
        second,
    })
}

/// `"Sun Nov  6 08:49:37 1994"`, what C's `asctime()` writes.
fn read_asctime(date: &str, is_word_character: &impl Fn(char) -> bool) -> Option<DateFields> {
    let mut reader = Reader { rest: date };
    reader.word(3, 3, is_word_character)?;
    reader.text(" ")?;
    let month = reader.word(3, 3, is_word_character)?;
    reader.text(" ")?;
    // A day under 10 may be padded with a space instead of a zero.
    let day = match reader.text(" ") {
        Some(()) => reader.number(1)?,
        None => reader.number(2)?,
    };
    reader.text(" ")?;
    let (hour, minute, second) = reader.clock()?;
    reader.text(" ")?;
    let year = reader.number(4)?;
    reader.end()?;
    let month = month_number(month);
    Some(DateFields {
        year,
        month,
        day,
        hour,
        minute,
        second,
    })
}

/// Reads a text from left to right. Each method gives `None` if what it
/// expects isn't next. `'text` is a "lifetime": what is left of the date is a
/// view into the caller's text, not a copy, and can't outlive it.
struct Reader<'text> {
    rest: &'text str,
}

impl<'text> Reader<'text> {
    fn text(&mut self, expected: &str) -> Option<()> {
        self.rest = self.rest.strip_prefix(expected)?;
        Some(())
    }

    /// A word of `shortest` to `longest` characters.
    fn word(
        &mut self,
        shortest: usize,
        longest: usize,
        is_word_character: &impl Fn(char) -> bool,
    ) -> Option<&'text str> {
        let mut count = 0;
        let mut length_in_bytes = 0;
        for character in self.rest.chars() {
            if !is_word_character(character) {
                break;
            }
            count += 1;
            length_in_bytes += character.len_utf8();
        }
        if count < shortest || count > longest {
            return None;
        }
        let (word, rest) = self.rest.split_at(length_in_bytes);
        self.rest = rest;
        Some(word)
    }

    /// A number of exactly `digit_count` ASCII digits.
    fn number(&mut self, digit_count: usize) -> Option<i64> {
        let mut number = 0;
        for _ in 0..digit_count {
            let digit = self.rest.chars().next()?.to_digit(10)?;
            number = number * 10 + i64::from(digit);
            self.rest = &self.rest[1..];
        }
        Some(number)
    }

    /// `"08:49:37"`.
    fn clock(&mut self) -> Option<(i64, i64, i64)> {
        let hour = self.number(2)?;
        self.text(":")?;
        let minute = self.number(2)?;
        self.text(":")?;
        let second = self.number(2)?;
        Some((hour, minute, second))
    }

    /// The end of the text. Like Python's `$`, one final newline may remain.
    fn end(&mut self) -> Option<()> {
        if self.rest.is_empty() || self.rest == "\n" {
            Some(())
        } else {
            None
        }
    }
}

fn month_number(name: &str) -> Option<i64> {
    for (number, month) in (1..).zip(MONTHS) {
        if name.eq_ignore_ascii_case(month) {
            return Some(number);
        }
    }
    None
}

fn days_in_month(year: i64, month: i64) -> i64 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// The two functions below are Howard Hinnant's well-known calendar arithmetic.
// They count years from March, so the leap day is the last of the year, and use
// that the calendar repeats every 400 years (146,097 days). 719,468 is the
// number of days from 0000-03-01 to 1970-01-01.

/// The number of days from 1970-01-01 to a date.
fn day_of_date(year: i64, month: i64, day: i64) -> i64 {
    let march_year = if month <= 2 { year - 1 } else { year };
    let era = march_year.div_euclid(400);
    let year_of_era = march_year.rem_euclid(400);
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date `days` after 1970-01-01, as `(year, month, day)`.
fn date_of_day(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let mut year = era * 400 + year_of_era;
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    // HttpDateProcessingTests.test_http_date
    #[test]
    fn a_time_is_written_as_an_http_date() {
        assert_eq!(http_date(1_167_616_461.0).unwrap(), "Mon, 01 Jan 2007 01:54:21 GMT");
    }

    // HttpDateProcessingTests.test_parsing_rfc1123, test_parsing_asctime
    #[test]
    fn the_full_year_formats_are_read() {
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT"), Ok(784_111_777));
        assert_eq!(parse_http_date("Sun Nov  6 08:49:37 1994"), Ok(784_111_777));
    }

    // HttpDateProcessingTests.test_parsing_rfc850
    #[test]
    fn a_two_digit_year_is_at_most_fifty_years_ahead() {
        let cases = [
            (2019, "Tuesday, 31-Dec-69 08:49:37 GMT", "Tue, 31 Dec 2069 08:49:37 GMT"),
            (2019, "Tuesday, 10-Nov-70 08:49:37 GMT", "Tue, 10 Nov 1970 08:49:37 GMT"),
            (2019, "Sunday, 06-Nov-94 08:49:37 GMT", "Sun, 06 Nov 1994 08:49:37 GMT"),
            (
                2020,
                "Wednesday, 31-Dec-70 08:49:37 GMT",
                "Wed, 31 Dec 2070 08:49:37 GMT",
            ),
            (2020, "Friday, 31-Dec-71 08:49:37 GMT", "Fri, 31 Dec 1971 08:49:37 GMT"),
            (2048, "Sunday, 31-Dec-00 08:49:37 GMT", "Sun, 31 Dec 2000 08:49:37 GMT"),
            (2048, "Friday, 31-Dec-99 08:49:37 GMT", "Fri, 31 Dec 1999 08:49:37 GMT"),
        ];
        for (current_year, text, expected) in cases {
            let fields = read_http_date(text, is_word_character).unwrap();
            let seconds = fields.timestamp(current_year).unwrap();
            assert_eq!(http_date(seconds as f64).unwrap(), expected, "{text}");
        }
    }

    // HttpDateProcessingTests.test_parsing_asctime_nonascii_digits
    #[test]
    fn digits_of_other_scripts_are_refused() {
        assert!(parse_http_date("Sun Nov  6 08:49:37 １９９４").is_err());
        assert!(parse_http_date("Sun Nov １２ 08:49:37 1994").is_err());
    }

    // HttpDateProcessingTests.test_parsing_year_less_than_70
    #[test]
    fn a_small_four_digit_year_is_read_as_a_two_digit_one() {
        let seconds = parse_http_date("Sun Nov  6 08:49:37 0037").unwrap();
        assert!(http_date(seconds as f64).unwrap().contains("Nov 2037"));
    }

    // Not in Django's tests: `$` in Python's regular expressions.
    #[test]
    fn one_final_newline_is_allowed() {
        assert!(parse_http_date("Sun Nov  6 08:49:37 1994\n").is_ok());
        assert!(parse_http_date("Sun Nov  6 08:49:37 1994\n\n").is_err());
    }

    #[test]
    fn an_impossible_date_or_time_is_an_error() {
        assert_eq!(
            parse_http_date("Sun, 30 Feb 1994 08:49:37 GMT"),
            Err(HttpError::InvalidDate)
        );
        assert_eq!(parse_http_date("yesterday"), Err(HttpError::NotAnHttpDate));
        assert_eq!(http_date(f64::NAN), Err(HttpError::TimestampOutOfRange));
        assert_eq!(http_date(253_402_300_800.0), Err(HttpError::TimestampOutOfRange));
    }
}
