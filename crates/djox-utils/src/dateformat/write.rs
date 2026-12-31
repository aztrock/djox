//! Writing the pieces of a format string for one moment: a method of Django's
//! `DateFormat` is a case of a `match` here.

// `Write` adds `write!` to a `String`, like `print(..., file=buffer)`.
use std::fmt::{self, Write};

use super::calendar::{day_of_year, days_since_1970, iso_year_and_week, weekday};
use super::{Moment, Piece, TimeZoneAtMoment, Words};
use crate::datetime::days_in_month;
use crate::{Date, Time};

// The English words, which are also the ones to translate (`django.utils.dates`).
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const SHORT_WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const SHORT_MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
/// The Associated Press style.
const PRESS_MONTHS: [&str; 12] = [
    "Jan.", "Feb.", "March", "April", "May", "June", "July", "Aug.", "Sept.", "Oct.", "Nov.", "Dec.",
];
/// `r` is for emails and always in English.
const EMAIL_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A specifier that needs something the [`Moment`] doesn't have: the hour of a
/// day without a time, or the seconds since 1970 without a time zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnwritableSpecifier {
    pub specifier: char,
}

/// The message of the error. `Display` is like Python's `__str__`.
impl fmt::Display for UnwritableSpecifier {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the value has no {:?} to write", self.specifier)
    }
}

/// Marks it as an error type, so it works with Rust's `?` and other libraries.
impl std::error::Error for UnwritableSpecifier {}

/// The pieces written for `moment`, with the words of `words`.
///
/// `&mut dyn Words` is any object that follows the `Words` protocol.
pub fn write_pieces(pieces: &[Piece], moment: &Moment, words: &mut dyn Words) -> Result<String, UnwritableSpecifier> {
    let mut written = String::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) => written.push_str(text),
            Piece::Specifier(specifier) => {
                // The helpers answer `None` when the moment lacks something.
                // `ok_or` turns that into an error and `?` returns it now.
                write_specifier(&mut written, *specifier, moment, words)
                    .ok_or(UnwritableSpecifier { specifier: *specifier })?;
            }
        }
    }
    Ok(written)
}

/// Adds what one specifier stands for. Specifiers are about the time of day,
/// the time zone or the date, and each group has its own function.
fn write_specifier(written: &mut String, specifier: char, moment: &Moment, words: &mut dyn Words) -> Option<()> {
    match specifier {
        'a' | 'A' | 'f' | 'g' | 'G' | 'h' | 'H' | 'i' | 'P' | 's' | 'u' => {
            // `?` on an `Option` returns `None` now if there is no time.
            write_time_specifier(written, specifier, moment.time?, words)
        }
        'e' | 'O' | 'T' | 'Z' => {
            // Django refuses these for a date alone, zone or not.
            moment.time?;
            write_time_zone_specifier(written, specifier, moment.time_zone.as_ref());
            Some(())
        }
        _ => write_date_specifier(written, specifier, moment, words),
    }
}

fn write_time_specifier(written: &mut String, specifier: char, time: Time, words: &mut dyn Words) -> Option<()> {
    let twelve_hour = match time.hour % 12 {
        0 => 12,
        hour => hour,
    };
    // Writing to a `String` can't fail: `.ok()?` is only there to satisfy Rust.
    match specifier {
        'a' => {
            let text = if time.hour > 11 { "p.m." } else { "a.m." };
            written.push_str(&words.translate(None, text));
        }
        'A' => {
            let text = if time.hour > 11 { "PM" } else { "AM" };
            written.push_str(&words.translate(None, text));
        }
        'f' if time.minute == 0 => write!(written, "{twelve_hour}").ok()?,
        'f' => write!(written, "{twelve_hour}:{:02}", time.minute).ok()?,
        'g' => write!(written, "{twelve_hour}").ok()?,
        'G' => write!(written, "{}", time.hour).ok()?,
        'h' => write!(written, "{twelve_hour:02}").ok()?,
        'H' => write!(written, "{:02}", time.hour).ok()?,
        'i' => write!(written, "{:02}", time.minute).ok()?,
        'P' if time.minute == 0 && time.hour == 0 => written.push_str(&words.translate(None, "midnight")),
        'P' if time.minute == 0 && time.hour == 12 => written.push_str(&words.translate(None, "noon")),
        'P' => {
            write_time_specifier(written, 'f', time, words)?;
            written.push(' ');
            write_time_specifier(written, 'a', time, words)?;
        }
        's' => write!(written, "{:02}", time.second).ok()?,
        'u' => write!(written, "{:06}", time.microsecond).ok()?,
        _ => return None,
    }
    Some(())
}

/// Without a time zone, all of these write nothing.
fn write_time_zone_specifier(written: &mut String, specifier: char, time_zone: Option<&TimeZoneAtMoment>) {
    // `let ... else` takes the value out of the `Option`, or leaves.
    let Some(zone) = time_zone else {
        return;
    };
    match specifier {
        'e' if zone.belongs_to_value => written.push_str(&zone.name),
        'T' => written.push_str(&zone.name),
        'O' => {
            let (sign, hours, minutes, _seconds) = split_offset(zone.offset_seconds);
            // Writing to a `String` can't fail, so the answer is ignored (`let _`).
            let _ = write!(written, "{sign}{hours:02}{minutes:02}");
        }
        'Z' => {
            let _ = write!(written, "{}", zone.offset_seconds);
        }
        _ => {}
    }
}

fn write_date_specifier(written: &mut String, specifier: char, moment: &Moment, words: &mut dyn Words) -> Option<()> {
    let date = moment.date?;
    // Lists count from 0 and months from 1.
    let month = usize::from(date.month) - 1;
    match specifier {
        'b' => written.push_str(&words.translate(None, SHORT_MONTHS[month])),
        'c' => write_iso_format(written, date, moment)?,
        'd' => write!(written, "{:02}", date.day).ok()?,
        'D' => written.push_str(&words.translate(None, SHORT_WEEKDAYS[usize::from(weekday(date))])),
        'E' => written.push_str(&words.translate(Some("alt. month"), MONTHS[month])),
        'F' => written.push_str(&words.translate(None, MONTHS[month])),
        'I' => {
            if let Some(zone) = &moment.time_zone {
                written.push(if zone.is_daylight_saving { '1' } else { '0' });
            }
        }
        'j' => write!(written, "{}", date.day).ok()?,
        'l' => written.push_str(&words.translate(None, WEEKDAYS[usize::from(weekday(date))])),
        // Python writes a `bool` as `True` or `False`.
        'L' => written.push_str(if days_in_month(date.year, 2) == 29 {
            "True"
        } else {
            "False"
        }),
        'm' => write!(written, "{:02}", date.month).ok()?,
        'M' => {
            let short_month = words.translate(None, SHORT_MONTHS[month]);
            written.push_str(&words.title(&short_month));
        }
        'n' => write!(written, "{}", date.month).ok()?,
        'N' => written.push_str(&words.translate(Some("abbrev. month"), PRESS_MONTHS[month])),
        'o' => write!(written, "{}", iso_year_and_week(date).0).ok()?,
        'r' => write_email_date(written, date, moment)?,
        'S' => written.push_str(ordinal_suffix(date.day)),
        't' => write!(written, "{}", days_in_month(date.year, date.month)).ok()?,
        'U' => write!(written, "{}", seconds_since_1970(date, moment)?).ok()?,
        // Django counts from Sunday here, Python from Monday.
        'w' => write!(written, "{}", (weekday(date) + 1) % 7).ok()?,
        'W' => write!(written, "{}", iso_year_and_week(date).1).ok()?,
        'y' => write!(written, "{:02}", date.year % 100).ok()?,
        'Y' => write!(written, "{:04}", date.year).ok()?,
        'z' => write!(written, "{}", day_of_year(date)).ok()?,
        _ => return None,
    }
    Some(())
}

/// Python's `isoformat()`: `"2008-01-02T10:30:00.000123+01:00"`. The offset is
/// written only for a value with a zone of its own.
fn write_iso_format(written: &mut String, date: Date, moment: &Moment) -> Option<()> {
    write!(written, "{:04}-{:02}-{:02}", date.year, date.month, date.day).ok()?;
    let Some(time) = moment.time else {
        return Some(());
    };
    write!(written, "T{:02}:{:02}:{:02}", time.hour, time.minute, time.second).ok()?;
    if time.microsecond != 0 {
        write!(written, ".{:06}", time.microsecond).ok()?;
    }
    if let Some(zone) = &moment.time_zone
        && zone.belongs_to_value
    {
        let (sign, hours, minutes, seconds) = split_offset(zone.offset_seconds);
        write!(written, "{sign}{hours:02}:{minutes:02}").ok()?;
        if seconds != 0 {
            write!(written, ":{seconds:02}").ok()?;
        }
    }
    Some(())
}

/// RFC 5322, as in emails: `"Thu, 21 Dec 2000 16:01:07 +0200"`. A date
/// without a time is its midnight.
fn write_email_date(written: &mut String, date: Date, moment: &Moment) -> Option<()> {
    let zone = moment.time_zone.as_ref()?;
    let (hour, minute, second) = match moment.time {
        Some(time) => (time.hour, time.minute, time.second),
        None => (0, 0, 0),
    };
    let weekday = SHORT_WEEKDAYS[usize::from(weekday(date))];
    let month = EMAIL_MONTHS[usize::from(date.month) - 1];
    let (day, year) = (date.day, date.year);
    write!(
        written,
        "{weekday}, {day:02} {month} {year:04} {hour:02}:{minute:02}:{second:02} "
    )
    .ok()?;
    let (sign, hours, minutes, seconds) = split_offset(zone.offset_seconds);
    write!(written, "{sign}{hours:02}{minutes:02}").ok()?;
    if seconds != 0 {
        write!(written, "{seconds:02}").ok()?;
    }
    Some(())
}

/// An offset as its sign, hours, minutes and seconds.
fn split_offset(offset_seconds: i32) -> (char, u32, u32, u32) {
    let sign = if offset_seconds < 0 { '-' } else { '+' };
    let total = offset_seconds.unsigned_abs();
    (sign, total / 3600, total / 60 % 60, total % 60)
}

/// Python's `int(value.timestamp())` for a value with its own zone, or `None`.
/// For a value without one, Python asks the machine's clock settings.
fn seconds_since_1970(date: Date, moment: &Moment) -> Option<i64> {
    let zone = moment.time_zone.as_ref().filter(|zone| zone.belongs_to_value)?;
    let time = moment.time?;
    let clock = i64::from(time.hour) * 3600 + i64::from(time.minute) * 60 + i64::from(time.second);
    let whole_seconds = days_since_1970(date) * 86_400 + clock - i64::from(zone.offset_seconds);
    let microseconds = whole_seconds * 1_000_000 + i64::from(time.microsecond);
    // Python divides to a `float` and `int()` cuts it towards zero. Far from
    // 1970 the `float` rounds, so we add the two parts as `float`s too.
    let seconds = (microseconds / 1_000_000) as f64 + (microseconds % 1_000_000) as f64 / 1e6;
    Some(seconds as i64)
}

/// English: 1st, 2nd, 3rd, 4th... and 11th, 12th, 13th.
fn ordinal_suffix(day: u8) -> &'static str {
    if (11..=13).contains(&day) {
        return "th";
    }
    match day % 10 {
        1 => "st",
        2 => "nd",
        3 => "rd",
        _ => "th",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dateformat::{English, TimeZoneAtMoment, split_format};
    use crate::{Date, Time};

    /// 1979-07-08 22:00 (a Sunday), as naive as in most of Django's tests.
    fn birthday() -> Moment {
        moment((1979, 7, 8), (22, 0, 0, 0))
    }

    fn moment((year, month, day): (i32, u8, u8), (hour, minute, second, microsecond): (u8, u8, u8, u32)) -> Moment {
        Moment {
            date: Some(Date { year, month, day }),
            time: Some(Time {
                hour,
                minute,
                second,
                microsecond,
            }),
            time_zone: None,
        }
    }

    fn with_time_zone(mut moment: Moment, offset_seconds: i32, name: &str, belongs_to_value: bool) -> Moment {
        moment.time_zone = Some(TimeZoneAtMoment {
            offset_seconds,
            name: name.to_string(),
            is_daylight_saving: false,
            belongs_to_value,
        });
        moment
    }

    fn format(moment: &Moment, format_string: &str) -> String {
        write_pieces(&split_format(format_string), moment, &mut English).unwrap()
    }

    fn refused(moment: &Moment, format_string: &str) -> char {
        write_pieces(&split_format(format_string), moment, &mut English)
            .unwrap_err()
            .specifier
    }

    // utils_tests.test_dateformat.DateFormatTests.test_date_formats
    #[test]
    fn django_test_date_formats() {
        for (specifier, expected) in [
            ("b", "jul"),
            ("d", "08"),
            ("D", "Sun"),
            ("E", "July"),
            ("F", "July"),
            ("j", "8"),
            ("l", "Sunday"),
            ("L", "False"),
            ("m", "07"),
            ("M", "Jul"),
            ("n", "7"),
            ("N", "July"),
            ("o", "1979"),
            ("S", "th"),
            ("t", "31"),
            ("w", "0"),
            ("W", "27"),
            ("y", "79"),
            ("Y", "1979"),
            ("z", "189"),
        ] {
            assert_eq!(format(&birthday(), specifier), expected, "{specifier}");
        }
    }

    // utils_tests.test_dateformat.DateFormatTests.test_time_formats and test_am_pm
    #[test]
    fn django_test_time_formats() {
        for (specifier, expected) in [
            ("a", "p.m."),
            ("A", "PM"),
            ("f", "10"),
            ("g", "10"),
            ("G", "22"),
            ("h", "10"),
            ("H", "22"),
            ("i", "00"),
            ("P", "10 p.m."),
            ("s", "00"),
            ("u", "000000"),
        ] {
            assert_eq!(format(&birthday(), specifier), expected, "{specifier}");
        }
        let morning = moment((2000, 1, 1), (7, 0, 0, 0));
        assert_eq!(format(&morning, "a A"), "a.m. AM");
    }

    // utils_tests.test_dateformat.DateFormatTests.test_P_format
    #[test]
    fn django_test_p_format() {
        for (hour, minute, expected) in [
            (0, 0, "midnight"),
            (12, 0, "noon"),
            (4, 0, "4 a.m."),
            (8, 30, "8:30 a.m."),
            (16, 0, "4 p.m."),
            (20, 30, "8:30 p.m."),
        ] {
            assert_eq!(format(&moment((2000, 1, 1), (hour, minute, 0, 0)), "P"), expected);
        }
    }

    // utils_tests.test_dateformat.DateFormatTests.test_dateformat, test_microsecond,
    // test_date_formats_c_format, test_day_of_year_leap and the years before 1000
    #[test]
    fn django_test_other_formats() {
        assert_eq!(format(&birthday(), r"Y z \C\E\T"), "1979 189 CET");
        assert_eq!(format(&birthday(), r"jS \o\f F"), "8th of July");
        assert_eq!(format(&moment((2009, 5, 16), (0, 0, 0, 123)), "u"), "000123");
        let timestamp = moment((2008, 5, 19), (11, 45, 23, 123_456));
        assert_eq!(format(&timestamp, "c"), "2008-05-19T11:45:23.123456");
        assert_eq!(format(&moment((2000, 12, 31), (0, 0, 0, 0)), "z"), "366");
        assert_eq!(format(&moment((42, 9, 8), (5, 0, 0, 0)), "y Y"), "42 0042");
    }

    // utils_tests.test_dateformat.DateFormatTests.test_S_format and test_twelve_hour_format
    #[test]
    fn django_test_s_and_twelve_hours() {
        for day in 1..=31 {
            let expected = match day {
                1 | 21 | 31 => "st",
                2 | 22 => "nd",
                3 | 23 => "rd",
                _ => "th",
            };
            assert_eq!(format(&moment((1970, 1, day), (0, 0, 0, 0)), "S"), expected);
        }
        for (hour, expected) in [(0, "12 12"), (1, "1 01"), (12, "12 12"), (13, "1 01"), (23, "11 11")] {
            assert_eq!(format(&moment((2000, 1, 1), (hour, 0, 0, 0)), "g h"), expected);
        }
    }

    // utils_tests.test_dateformat.DateFormatTests.test_timezones
    #[test]
    fn django_test_timezones() {
        let default_zone = with_time_zone(birthday(), 3600, "CET", false);
        assert_eq!(format(&default_zone, "e|O|T|Z|I"), "|+0100|CET|3600|0");
        assert_eq!(format(&default_zone, "r"), "Sun, 08 Jul 1979 22:00:00 +0100");
        let aware = with_time_zone(moment((2009, 5, 16), (5, 30, 30, 0)), -12_600, "-0330", true);
        assert_eq!(format(&aware, "e|O|Z"), "-0330|-0330|-12600");
        assert_eq!(format(&aware, "r"), "Sat, 16 May 2009 05:30:30 -0330");
        assert_eq!(format(&aware, "c"), "2009-05-16T05:30:30-03:30");
        assert_eq!(format(&birthday(), "e|O|T|Z|I"), "||||");
    }

    // utils_tests.test_dateformat.DateFormatTests.test_epoch
    #[test]
    fn django_test_epoch() {
        let epoch = with_time_zone(moment((1970, 1, 1), (0, 0, 0, 0)), 0, "UTC", true);
        assert_eq!(format(&epoch, "U e"), "0 UTC");
    }

    #[test]
    fn seconds_since_1970_drop_the_fraction_towards_zero() {
        let before = with_time_zone(moment((1969, 12, 31), (23, 59, 58, 500_000)), 0, "UTC", true);
        assert_eq!(format(&before, "U"), "-1");
        // Far from 1970, Python's float is too coarse to keep .999999 and rounds up.
        let far = with_time_zone(moment((9999, 1, 1), (0, 0, 0, 999_999)), 0, "UTC", true);
        assert_eq!(format(&far, "U"), "253370764801");
    }

    #[test]
    fn an_offset_with_seconds_is_written_where_python_writes_it() {
        let old = with_time_zone(moment((1880, 1, 1), (0, 0, 0, 0)), 3020, "LMT", true);
        assert_eq!(format(&old, "O Z"), "+0050 3020");
        assert_eq!(format(&old, "c"), "1880-01-01T00:00:00+00:50:20");
        assert_eq!(format(&old, "r"), "Thu, 01 Jan 1880 00:00:00 +005020");
    }

    // utils_tests.test_dateformat.DateFormatTests.test_invalid_time_format_specifiers
    #[test]
    fn a_date_without_a_time_refuses_time_specifiers() {
        let mut date = birthday();
        date.time = None;
        for specifier in [
            "a", "A", "f", "g", "G", "h", "H", "i", "P", "s", "u", "e", "O", "T", "Z",
        ] {
            assert_eq!(refused(&date, specifier).to_string(), specifier);
        }
        assert_eq!(format(&date, "c I"), "1979-07-08 ");
    }

    #[test]
    fn what_needs_more_than_the_moment_has_is_refused() {
        let mut time = birthday();
        time.date = None;
        for specifier in ['Y', 'D', 'I', 'c', 'r', 'U'] {
            assert_eq!(refused(&time, &specifier.to_string()), specifier);
        }
        // Without a time zone, there is no saying how long ago it was.
        assert_eq!(refused(&birthday(), "U"), 'U');
        assert_eq!(refused(&birthday(), "r"), 'r');
        assert_eq!(refused(&with_time_zone(birthday(), 0, "UTC", false), "U"), 'U');
    }
}
