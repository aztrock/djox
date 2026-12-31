//! Reading dates, times and durations written as text: Django's
//! `django/utils/dateparse.py`.
//!
//! Like Django's, `parse_date()`, `parse_time()` and `parse_datetime()` first
//! read the text as Python's `fromisoformat()` does (`isoformat.rs`), and only
//! then try a pattern of their own, which also reads `"2012-4-9 4:8:16"`.
//! Pythons don't all agree on `fromisoformat()`, so these take [`IsoRules`].

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::digits::with_ascii_digits;
use crate::isoformat::{date_from_isoformat, datetime_from_isoformat, time_from_isoformat};
use crate::{Date, DateTime, Duration, Error, IsoRules, Time, TimeZone};

// The patterns below are Django's. `[0-9]` replaces its `\d`, as
// `with_ascii_digits()` runs first, and `\n?$` its `$`: in Python, `$` also
// matches just before a final newline.
//
// A `LazyLock` is made the first time it is used and then kept, like Python's
// `@functools.cache` on a function without arguments.

/// `"2012-4-9"`.
static DATE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^(?P<year>[0-9]{4})-(?P<month>[0-9]{1,2})-(?P<day>[0-9]{1,2})",
        r"\n?$",
    ))
});

/// `"4:8:16.5"`.
static TIME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^(?P<hour>[0-9]{1,2}):(?P<minute>[0-9]{1,2})",
        r"(?::(?P<second>[0-9]{1,2})(?:[.,](?P<microsecond>[0-9]{1,6})[0-9]{0,6})?)?",
        r"\n?$",
    ))
});

/// `"2012-4-9 4:8:16 +0230"`. The list after the microseconds is what `\s`
/// means in Python: every kind of white space Unicode has.
static DATETIME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^(?P<year>[0-9]{4})-(?P<month>[0-9]{1,2})-(?P<day>[0-9]{1,2})",
        r"[T ](?P<hour>[0-9]{1,2}):(?P<minute>[0-9]{1,2})",
        r"(?::(?P<second>[0-9]{1,2})(?:[.,](?P<microsecond>[0-9]{1,6})[0-9]{0,6})?)?",
        r"[\t-\r\x1C- \x85\xA0\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}]*",
        r"(?P<time_zone>Z|[+-][0-9]{2}(?::?[0-9]{2})?)?",
        r"\n?$",
    ))
});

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

/// Reads a date: `"2012-04-23"`, or any of `date.fromisoformat()`'s ways.
///
/// `Ok(None)` means the text isn't a date; an error, that it is written like
/// one but there is no such day.
pub fn parse_date(text: &str, rules: IsoRules) -> Result<Option<Date>, Error> {
    if let Some(date) = date_from_isoformat(text, rules) {
        return Ok(Some(date));
    }
    let text = with_ascii_digits(text);
    let Some(found) = DATE.captures(&text) else {
        return Ok(None);
    };
    date_from_parts(&found).map(Some)
}

/// Reads a time of day: `"09:15"`, `"09:15:30.5"`... An offset from UTC is
/// accepted where `time.fromisoformat()` accepts it, and dropped.
///
/// `Ok(None)` means the text isn't a time; an error, that it is written like
/// one but there is no such time.
pub fn parse_time(text: &str, rules: IsoRules) -> Result<Option<Time>, Error> {
    if let Some(time) = time_from_isoformat(text, rules) {
        return Ok(Some(time));
    }
    let text = with_ascii_digits(text);
    let Some(found) = TIME.captures(&text) else {
        return Ok(None);
    };
    time_from_parts(&found).map(Some)
}

/// Reads a date and time: `"2012-04-23T09:15:00+02:30"`. The time zone is
/// `None` if the text has no offset.
///
/// `Ok(None)` means the text isn't a date and time; an error, that it is
/// written like one but there is no such moment or offset.
pub fn parse_datetime(text: &str, rules: IsoRules) -> Result<Option<DateTime>, Error> {
    if let Some(moment) = datetime_from_isoformat(text, rules) {
        return Ok(Some(moment));
    }
    let text = with_ascii_digits(text);
    let Some(found) = DATETIME.captures(&text) else {
        return Ok(None);
    };
    let time_zone = match found.name("time_zone") {
        Some(part) => Some(time_zone_from_text(part.as_str())?),
        None => None,
    };
    Ok(Some(DateTime {
        date: date_from_parts(&found)?,
        time: time_from_parts(&found)?,
        time_zone,
    }))
}

fn date_from_parts(found: &Captures<'_>) -> Result<Date, Error> {
    // Four digits fit an `i32`, two fit a `u8`: `as` loses nothing.
    let year = whole_number(found, "year") as i32;
    let month = whole_number(found, "month") as u8;
    let day = whole_number(found, "day") as u8;
    Date::new(year, month, day)
}

fn time_from_parts(found: &Captures<'_>) -> Result<Time, Error> {
    let hour = whole_number(found, "hour") as u8;
    let minute = whole_number(found, "minute") as u8;
    let second = whole_number(found, "second") as u8;
    let microsecond = fraction_as_microseconds(found, "microsecond");
    Time::new(hour, minute, second, microsecond)
}

/// The number a part holds, or zero if the text didn't have that part.
fn whole_number(found: &Captures<'_>, name: &str) -> u32 {
    let Some(part) = found.name(name) else { return 0 };
    // The patterns only let through what `parse()` can read.
    part.as_str().parse().unwrap_or(0)
}

/// The time zone the pattern found: `"Z"`, `"+02"`, `"-0230"` or `"+02:30"`.
/// Django names the last three after their offset (`get_fixed_timezone()`).
fn time_zone_from_text(text: &str) -> Result<TimeZone, Error> {
    if text == "Z" {
        return TimeZone::new(0, None);
    }
    // `&text[1..3]` is Python's `text[1:3]`. The pattern made it all ASCII.
    let hours: i64 = text[1..3].parse().unwrap_or(0);
    let mut extra_minutes: i64 = 0;
    if text.len() > 3 {
        extra_minutes = text[text.len() - 2..].parse().unwrap_or(0);
    }
    let mut minutes = hours * 60 + extra_minutes;
    if text.starts_with('-') {
        minutes = -minutes;
    }
    // "-00:00" is zero, so its name starts with "+".
    let sign = if minutes < 0 { '-' } else { '+' };
    let distance = minutes.abs();
    let name = format!("{sign}{:02}{:02}", distance / 60, distance % 60);
    TimeZone::new(minutes * 60 * 1_000_000, Some(name))
}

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
    clock.add(f64::from(fraction_as_microseconds(found, "microseconds")), 1)?;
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
fn fraction_as_microseconds(found: &Captures<'_>, name: &str) -> u32 {
    // The ISO pattern has no such part: its seconds hold their own fraction.
    let Some(digits) = found.name(name) else {
        return 0;
    };
    format!("{:0<6}", digits.as_str()).parse().unwrap_or(0)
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

/// Django's tests for the dates and times of this file
/// (`utils_tests.test_dateparse.DateParseTests`), in Rust.
#[cfg(test)]
mod date_tests {
    use super::*;

    /// Django's tests give the same answers with either Python's rules.
    const BOTH_RULES: [IsoRules; 2] = [IsoRules::PYTHON_3_11, IsoRules::PYTHON_3_14];

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    fn time(hour: u8, minute: u8, second: u8, microsecond: u32) -> Time {
        Time::new(hour, minute, second, microsecond).unwrap()
    }

    // test_parse_date
    #[test]
    fn dates() {
        for rules in BOTH_RULES {
            assert_eq!(parse_date("2012-04-23", rules), Ok(Some(date(2012, 4, 23))));
            assert_eq!(parse_date("2012-4-9", rules), Ok(Some(date(2012, 4, 9))));
            assert_eq!(parse_date("20120423", rules), Ok(Some(date(2012, 4, 23))));
            assert_eq!(parse_date("2012423", rules), Ok(None));
            assert_eq!(parse_date("2012-04-56", rules), Err(Error::DateOutOfRange));
        }
    }

    // test_parse_time
    #[test]
    fn times() {
        let valid = [
            ("09:15:00", time(9, 15, 0, 0)),
            ("091500", time(9, 15, 0, 0)),
            ("10:10", time(10, 10, 0, 0)),
            ("10:20:30.400", time(10, 20, 30, 400_000)),
            ("10:20:30,400", time(10, 20, 30, 400_000)),
            ("4:8:16", time(4, 8, 16, 0)),
            // The time zone offset is ignored.
            ("00:05:23+04:00", time(0, 5, 23, 0)),
        ];
        let not_times = [
            "00:05:",
            "00:05:23,",
            "00:05:23+",
            "00:05:23+25:00",
            "4:18:101",
            "91500",
        ];
        for rules in BOTH_RULES {
            for (text, expected) in valid {
                assert_eq!(parse_time(text, rules), Ok(Some(expected)), "{text:?}");
            }
            for text in not_times {
                assert_eq!(parse_time(text, rules), Ok(None), "{text:?}");
            }
            assert_eq!(parse_time("09:15:90", rules), Err(Error::TimeOutOfRange));
        }
    }

    // test_parse_datetime
    #[test]
    fn datetimes() {
        // The minutes each text's time zone is ahead of UTC, or `None` without one.
        let morning = time(9, 15, 0, 0);
        let early = time(4, 8, 16, 0);
        let precise = time(10, 20, 30, 400_000);
        let day = date(2012, 4, 23);
        let other_day = date(2012, 4, 9);
        let valid = [
            ("2012-04-23", day, time(0, 0, 0, 0), None),
            ("2012-04-23T09:15:00", day, morning, None),
            ("2012-4-9 4:8:16", other_day, early, None),
            ("2012-04-23T09:15:00Z", day, morning, Some(0)),
            ("2012-4-9 4:8:16-0320", other_day, early, Some(-200)),
            ("2012-04-23T10:20:30.400+02:30", day, precise, Some(150)),
            ("2012-04-23T10:20:30.400+02", day, precise, Some(120)),
            ("2012-04-23T10:20:30.400-02", day, precise, Some(-120)),
            ("2012-04-23T10:20:30,400-02", day, precise, Some(-120)),
            ("2012-04-23T10:20:30.400 +0230", day, precise, Some(150)),
            ("2012-04-23T10:20:30,400 +00", day, precise, Some(0)),
            ("2012-04-23T10:20:30   -02", day, time(10, 20, 30, 0), Some(-120)),
        ];
        for rules in BOTH_RULES {
            for (text, date, time, minutes) in valid {
                let found = parse_datetime(text, rules).unwrap().unwrap();
                assert_eq!((found.date, found.time), (date, time), "{text:?}");
                let offset = found.time_zone.map(|zone| zone.offset);
                let expected = minutes.map(|minutes: i64| TimeZone::new(minutes * 60_000_000, None).unwrap().offset);
                assert_eq!(offset, expected, "{text:?}");
            }
            assert_eq!(parse_datetime("20120423091500", rules), Ok(None));
            assert!(parse_datetime("2012-04-56T09:15:90", rules).is_err());
        }
    }

    // Not in Django's tests: corners of its patterns.
    #[test]
    fn the_patterns_read_other_scripts_digits_newlines_and_any_white_space() {
        let rules = IsoRules::PYTHON_3_14;
        assert_eq!(parse_date("٢٠١٢-4-9\n", rules), Ok(Some(date(2012, 4, 9))));
        assert_eq!(parse_time("4:08\n", rules), Ok(Some(time(4, 8, 0, 0))));
        let found = parse_datetime("2012-4-9 4:08\u{2003}\u{1f}-0000", rules)
            .unwrap()
            .unwrap();
        assert_eq!(
            found.time_zone,
            Some(TimeZone::new(0, Some("+0000".to_string())).unwrap())
        );
        assert_eq!(parse_datetime("2012-4-9 4:08+24", rules), Err(Error::OffsetOutOfRange));
    }
}
