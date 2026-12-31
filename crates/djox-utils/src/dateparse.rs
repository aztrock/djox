//! Reading durations written as text: `parse_duration()` of Django's
//! `django/utils/dateparse.py`.
//!
//! `parse_date()`, `parse_time()` and `parse_datetime()` aren't here yet: they
//! start with Python's `fromisoformat()`, whose rules depend on the Python
//! version (3.14 reads `"24:00"`, 3.13 doesn't).

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::digits::with_ascii_digits;
use crate::{Duration, Error};

// The three patterns below are Django's. `[0-9]` replaces its `\d`, as
// `with_ascii_digits()` runs first, and `\n?$` its `$`: in Python, `$` also
// matches just before a final newline.
//
// A `LazyLock` is made the first time it is used and then kept, like Python's
// `@functools.cache` on a function without arguments.

/// `"3 days, 04:05:06.7"`: hours only count as hours when minutes and seconds
/// follow. (Django says so with a lookahead, which this crate's `regex` doesn't have.)
static STANDARD_DURATION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^(?:(?P<days>-?[0-9]+) (?:days?, )?)?",
        r"(?P<sign>-?)",
        r"(?:(?:(?P<hours>[0-9]+):)?(?P<minutes>[0-9]+):)?",
        r"(?P<seconds>[0-9]+)",
        r"(?:[.,](?P<microseconds>[0-9]{1,6})[0-9]{0,6})?\n?$",
    ))
});

/// The parts of ISO 8601 a `timedelta` can hold: `"P3DT4H5M6.7S"`, no months or years.
static ISO_8601_DURATION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^(?P<sign>[-+]?)P",
        r"(?:(?P<days>[0-9]+(?:[.,][0-9]+)?)D)?",
        r"(?:T",
        r"(?:(?P<hours>[0-9]+(?:[.,][0-9]+)?)H)?",
        r"(?:(?P<minutes>[0-9]+(?:[.,][0-9]+)?)M)?",
        r"(?:(?P<seconds>[0-9]+(?:[.,][0-9]+)?)S)?",
        r")?\n?$",
    ))
});

/// Postgres's intervals of days and time: `"3 days 04:05:06"`.
static POSTGRES_INTERVAL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^(?:(?P<days>-?[0-9]+) (?:days? ?))?",
        r"(?:(?P<sign>[-+])?",
        r"(?P<hours>[0-9]+):(?P<minutes>[0-9][0-9]):(?P<seconds>[0-9][0-9])",
        r"(?:\.(?P<microseconds>[0-9]{1,6}))?",
        r")?\n?$",
    ))
});

/// Compiles one of the patterns above. `expect` stops the program with that
/// message if it can't: only a mistake in this file could cause it, and the
/// tests would catch it.
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the patterns of this file are valid")
}

/// Reads a duration: `"3 days, 04:05:06.7"` (Python's and Django's way),
/// `"P3DT4H5M"` (ISO 8601) or `"3 days 04:05:06"` (Postgres).
///
/// `Ok(None)` means the text isn't a duration; an error, that it is one but
/// too long.
pub fn parse_duration(text: &str) -> Result<Option<Duration>, Error> {
    let text = with_ascii_digits(text);
    if let Some(found) = STANDARD_DURATION.captures(&text) {
        return duration_from_parts(&found, false).map(Some);
    }
    if let Some(found) = ISO_8601_DURATION.captures(&text) {
        // Only here the sign is for the whole duration, days included.
        return duration_from_parts(&found, true).map(Some);
    }
    if let Some(found) = POSTGRES_INTERVAL.captures(&text) {
        return duration_from_parts(&found, false).map(Some);
    }
    Ok(None)
}

/// The duration written by the parts a pattern found. `sign_includes_days`
/// says if a minus sign before the hours also makes the days negative.
fn duration_from_parts(found: &Captures<'_>, sign_includes_days: bool) -> Result<Duration, Error> {
    let mut days = MicrosecondSum::default();
    days.add(number(found, "days"), 24 * 60 * 60 * 1_000_000)?;

    let mut clock = MicrosecondSum::default();
    clock.add(fraction_as_microseconds(found), 1)?;
    clock.add(number(found, "seconds"), 1_000_000)?;
    clock.add(number(found, "minutes"), 60 * 1_000_000)?;
    clock.add(number(found, "hours"), 60 * 60 * 1_000_000)?;

    // Python makes a `timedelta` at each step, so each step must be within its limits.
    let mut days = checked(days.total())?;
    let mut clock = checked(clock.total())?;
    let is_negative = found.name("sign").is_some_and(|sign| sign.as_str() == "-");
    if is_negative {
        clock = checked(-clock)?;
        if sign_includes_days {
            days = checked(-days)?;
        }
    }
    Duration::from_microseconds(days + clock)
}

/// The same `microseconds`, or an error if no `Duration` can hold them.
fn checked(microseconds: i128) -> Result<i128, Error> {
    Duration::from_microseconds(microseconds)?;
    Ok(microseconds)
}

/// The number a part holds, or zero if the text didn't have that part.
fn number(found: &Captures<'_>, name: &str) -> f64 {
    let Some(part) = found.name(name) else { return 0.0 };
    // The patterns only let through what `parse()` can read.
    part.as_str().replace(',', ".").parse().unwrap_or(0.0)
}

/// The digits after the seconds, as microseconds: `"5"` is half a second,
/// so it is filled up to six digits, `500000`.
fn fraction_as_microseconds(found: &Captures<'_>) -> f64 {
    // The ISO pattern has no such part: its seconds hold their own fraction.
    let Some(digits) = found.name("microseconds") else {
        return 0.0;
    };
    format!("{:0<6}", digits.as_str()).parse().unwrap_or(0.0)
}

/// Adds up numbers with fractions, like `timedelta(hours=1.5, minutes=0.1)`.
///
/// Python keeps the whole microseconds as an exact integer and only the
/// leftovers as a float, and rounds once at the end. Adding plain floats
/// would give another microsecond now and then.
#[derive(Default)] // `MicrosecondSum::default()` starts both at zero
struct MicrosecondSum {
    whole: i128,
    leftover: f64,
}

impl MicrosecondSum {
    /// Adds `amount` units of `unit` microseconds each.
    fn add(&mut self, amount: f64, unit: i128) -> Result<(), Error> {
        // Longer than any duration in every unit (and too big for the integers below): stop here.
        // This also catches the infinity that a text with hundreds of digits becomes.
        if amount > 1e20 {
            return Err(Error::DurationOutOfRange);
        }
        // `trunc()` is the whole part (2.0 of 2.75), `fract()` the rest (0.75).
        self.whole += amount.trunc() as i128 * unit;
        let part_of_unit = amount.fract() * unit as f64;
        self.whole += part_of_unit.trunc() as i128;
        self.leftover += part_of_unit.fract();
        Ok(())
    }

    /// The sum, rounded to a whole microsecond. Exactly half goes to the even
    /// one, like Python's `round()`: 0.5 to 0, 1.5 to 2, 2.5 to 2.
    fn total(&self) -> i128 {
        let is_odd = (self.whole % 2) as f64;
        let mut rounded = self.leftover.round();
        if (rounded - self.leftover).abs() == 0.5 {
            rounded = 2.0 * ((self.leftover + is_odd) * 0.5).round() - is_odd;
        }
        self.whole + rounded as i128
    }
}

/// Django's tests for `parse_duration()`
/// (`utils_tests.test_dateparse.DurationParseTests`), in Rust. The same tests
/// also run from Python, in `tests/django_suite/utils_tests`.
#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: i128 = 1_000_000;
    const MINUTE: i128 = 60 * SECOND;
    const HOUR: i128 = 60 * MINUTE;
    const DAY: i128 = 24 * HOUR;

    /// Checks that `text` is read as a duration of that many microseconds.
    fn assert_reads(text: &str, microseconds: i128) {
        let expected = Duration::from_microseconds(microseconds).unwrap();
        assert_eq!(parse_duration(text), Ok(Some(expected)), "{text:?}");
    }

    fn assert_not_a_duration(text: &str) {
        assert_eq!(parse_duration(text), Ok(None), "{text:?}");
    }

    // test_parse_python_format: what `format(timedelta)` writes
    #[test]
    fn pythons_own_format() {
        assert_reads("4 days, 0:15:30.100000", 4 * DAY + 15 * MINUTE + 30 * SECOND + 100_000);
        assert_reads("10:15:30", 10 * HOUR + 15 * MINUTE + 30 * SECOND);
        assert_reads("4 days, 0:15:30", 4 * DAY + 15 * MINUTE + 30 * SECOND);
        assert_reads("1 day, 0:00:00", DAY);
        assert_reads("-4 days, 0:15:30", -4 * DAY + 15 * MINUTE + 30 * SECOND);
        assert_reads("0:15:30", 15 * MINUTE + 30 * SECOND);
        assert_reads("0:00:30", 30 * SECOND);
    }

    // test_parse_postgresql_format
    #[test]
    fn postgres_intervals() {
        assert_reads("1 day", DAY);
        assert_reads("-1 day", -DAY);
        assert_reads("1 day 0:00:01", DAY + SECOND);
        assert_reads("1 day -0:00:01", DAY - SECOND);
        assert_reads("-1 day -0:00:01", -DAY - SECOND);
        assert_reads("-1 day +0:00:01", -DAY + SECOND);
        assert_reads("4 days 0:15:30.1", 4 * DAY + 15 * MINUTE + 30 * SECOND + 100_000);
        assert_reads("4 days 0:15:30.0001", 4 * DAY + 15 * MINUTE + 30 * SECOND + 100);
        assert_reads("-4 days -15:00:30", -4 * DAY - 15 * HOUR - 30 * SECOND);
    }

    // test_seconds, test_minutes_seconds, test_hours_minutes_seconds, test_days
    #[test]
    fn a_clock_with_or_without_hours_and_days() {
        assert_reads("30", 30 * SECOND);
        assert_reads("15:30", 15 * MINUTE + 30 * SECOND);
        assert_reads("5:30", 5 * MINUTE + 30 * SECOND);
        assert_reads("10:15:30", 10 * HOUR + 15 * MINUTE + 30 * SECOND);
        assert_reads("1:15:30", HOUR + 15 * MINUTE + 30 * SECOND);
        assert_reads("100:200:300", 100 * HOUR + 200 * MINUTE + 300 * SECOND);
        assert_reads("4 15:30", 4 * DAY + 15 * MINUTE + 30 * SECOND);
        assert_reads("4 10:15:30", 4 * DAY + 10 * HOUR + 15 * MINUTE + 30 * SECOND);
    }

    // test_fractions_of_seconds
    #[test]
    fn fractions_of_a_second() {
        let whole = 15 * MINUTE + 30 * SECOND;
        assert_reads("15:30.1", whole + 100_000);
        assert_reads("15:30.01", whole + 10_000);
        assert_reads("15:30.001", whole + 1_000);
        assert_reads("15:30.0001", whole + 100);
        assert_reads("15:30.00001", whole + 10);
        assert_reads("15:30.000001", whole + 1);
        assert_reads("15:30,000001", whole + 1);
    }

    // test_negative
    #[test]
    fn negative_durations() {
        assert_reads("-4 15:30", -4 * DAY + 15 * MINUTE + 30 * SECOND);
        assert_reads("-172800", -2 * DAY);
        assert_reads("-15:30", -15 * MINUTE - 30 * SECOND);
        assert_reads("-1:15:30", -HOUR - 15 * MINUTE - 30 * SECOND);
        assert_reads("-30.1", -30 * SECOND - 100_000);
        assert_reads("-30,1", -30 * SECOND - 100_000);
        assert_reads("-00:01:01", -MINUTE - SECOND);
        assert_reads("-01:01", -61 * SECOND);
        assert_not_a_duration("-01:-01");
    }

    // test_iso_8601
    #[test]
    fn iso_8601_durations() {
        assert_reads("P4D", 4 * DAY);
        assert_reads("-P1D", -DAY);
        assert_reads("P0.5D", 12 * HOUR);
        assert_reads("P0,5D", 12 * HOUR);
        assert_reads("-P0.5D", -12 * HOUR);
        assert_reads("-P0,5D", -12 * HOUR);
        assert_reads("PT5H", 5 * HOUR);
        assert_reads("-PT5H", -5 * HOUR);
        assert_reads("PT5M", 5 * MINUTE);
        assert_reads("-PT5M", -5 * MINUTE);
        assert_reads("PT5S", 5 * SECOND);
        assert_reads("-PT5S", -5 * SECOND);
        assert_reads("PT0.000005S", 5);
        assert_reads("PT0,000005S", 5);
        assert_reads("-PT0.000005S", -5);
        assert_reads("-PT0,000005S", -5);
        assert_reads("-P4DT1H", -4 * DAY - HOUR);
        for text in ["P4Y", "P4M", "P4W", "P3(3D", "PT3)3H", "PT3|3M", "PT3/3S"] {
            assert_not_a_duration(text);
        }
    }

    // The rest isn't in Django's tests: what Python does in corners that are easy to get wrong in Rust.

    #[test]
    fn half_a_microsecond_is_rounded_to_the_even_one_like_python() {
        assert_reads("PT0.0000005S", 0);
        assert_reads("PT0.0000015S", 2);
        assert_reads("PT0.0000025S", 2);
    }

    #[test]
    fn a_final_newline_and_other_scripts_digits_are_accepted() {
        assert_reads("30\n", 30 * SECOND);
        assert_reads("٣ days", 3 * DAY);
        assert_not_a_duration("30\n\n");
    }

    #[test]
    fn a_duration_past_pythons_limits_is_an_error() {
        assert_reads("999999999 23:59:59", 1_000_000_000 * DAY - SECOND);
        for text in [
            "999999999 24:00:00",
            "1000000000 00:00:00",
            "-P999999999DT1S",
            &"9".repeat(400),
        ] {
            assert_eq!(parse_duration(text), Err(Error::DurationOutOfRange), "{text:?}");
        }
    }
}
