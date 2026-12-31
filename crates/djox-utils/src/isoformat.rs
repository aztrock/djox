//! Python's `date.fromisoformat()`, `time.fromisoformat()` and
//! `datetime.fromisoformat()`, as CPython 3.11 and later read them.
//!
//! `dateparse.rs` tries these first, like Django does. They read more than the
//! usual `2012-04-23T09:15:00`: `20120423`, the week dates `2012-W17-1`, any
//! character between date and time, `T09:15`, offsets like `+02:30:15.5`.
//!
//! The code follows CPython's `Modules/_datetimemodule.c`, odd corners
//! included, because Django shows them. It works on bytes, as CPython does:
//! all it looks for is ASCII.
//!
//! Each function returns `None` where Python raises `ValueError`.

use crate::datetime::days_in_month;
use crate::{Date, DateTime, Time, TimeZone};

/// Where Pythons differ. The differences arrived in patch releases too
/// (3.14.1 and 3.14.8 don't read alike), so each one is a setting of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IsoRules {
    /// `24:00` is midnight: `time(0, 0)`, or the next day's first moment.
    pub accepts_hour_24: bool,
    /// `10.5` is refused: only seconds can have a fraction.
    pub refuses_fraction_without_seconds: bool,
    /// `10:20:30.+05` is refused: a dot or comma needs digits after it.
    pub refuses_empty_fraction: bool,
    /// `10:20:30:40` is refused: a colon can't start the fraction.
    pub refuses_colon_after_seconds: bool,
    /// The offset `+00:00:00.5` is half a second, not UTC.
    pub keeps_offsets_under_a_second: bool,
    /// The date `20120423ab` is refused: nothing may follow the day.
    pub refuses_text_after_date: bool,
    /// `10Z`, a zero byte and more text is refused.
    pub refuses_text_after_z: bool,
}

impl IsoRules {
    /// The rules of CPython 3.11, 3.12 and 3.13.
    pub const PYTHON_3_11: IsoRules = IsoRules {
        accepts_hour_24: false,
        refuses_fraction_without_seconds: false,
        refuses_empty_fraction: false,
        refuses_colon_after_seconds: false,
        keeps_offsets_under_a_second: false,
        refuses_text_after_date: false,
        refuses_text_after_z: false,
    };

    /// The rules of CPython 3.14.8 and later.
    pub const PYTHON_3_14: IsoRules = IsoRules {
        accepts_hour_24: true,
        refuses_fraction_without_seconds: true,
        refuses_empty_fraction: true,
        refuses_colon_after_seconds: true,
        keeps_offsets_under_a_second: true,
        refuses_text_after_date: true,
        refuses_text_after_z: false,
    };
}

/// `date.fromisoformat(text)`.
pub fn date_from_isoformat(text: &str, rules: IsoRules) -> Option<Date> {
    // `b"..."` and `as_bytes()` are Python's `bytes`: `len()` counts bytes.
    let text = text.as_bytes();
    if !matches!(text.len(), 7 | 8 | 10) {
        return None;
    }
    read_date(text, text.len(), rules)
}

/// `time.fromisoformat(text)`, with the offset left out: Django drops it.
/// (A wrong offset still makes the whole text wrong.)
pub fn time_from_isoformat(text: &str, rules: IsoRules) -> Option<Time> {
    // `unwrap_or` is "this, or if there's none, that".
    let text = text.strip_prefix('T').unwrap_or(text);
    // The `?` returns `None` now, like a Python `return None`.
    let (mut clock, _time_zone) = read_time_and_offset(text.as_bytes(), rules)?;
    if clock.hour == 24 && rules.accepts_hour_24 {
        if !clock.is_on_the_hour() {
            return None;
        }
        clock.hour = 0;
    }
    // `ok()` turns a `Result` into an `Option`, forgetting which error it was.
    Time::new(clock.hour, clock.minute, clock.second, clock.microsecond).ok()
}

/// `datetime.fromisoformat(text)`.
pub fn datetime_from_isoformat(text: &str, rules: IsoRules) -> Option<DateTime> {
    if text.chars().count() < 7 {
        return None;
    }
    let bytes = text.as_bytes();
    let separator = separator_position(bytes)?;
    let mut date = read_date(bytes, separator, rules)?;
    let mut clock = Clock::default();
    let mut time_zone = None;
    if bytes.len() > separator {
        // Any one character separates date and time. It can take several
        // bytes, so skip a whole character. `text.get(a..)` is `text[a:]`,
        // or `None` if `a` is in the middle of a character.
        let mut rest = text.get(separator..)?.chars();
        rest.next();
        (clock, time_zone) = read_time_and_offset(rest.as_str().as_bytes(), rules)?;
    }
    if clock.hour == 24 && rules.accepts_hour_24 {
        if !clock.is_on_the_hour() {
            return None;
        }
        clock.hour = 0;
        date = day_after(date)?;
    }
    let time = Time::new(clock.hour, clock.minute, clock.second, clock.microsecond).ok()?;
    Some(DateTime { date, time, time_zone })
}

/// The byte at `position`, or zero past the end. CPython's text ends with a
/// zero byte, and its reader counts on finding it.
fn byte_at(text: &[u8], position: usize) -> u8 {
    // `&[u8]` is a borrowed piece of bytes, like a `memoryview`.
    text.get(position).copied().unwrap_or(0)
}

/// The number written by the `count` digits at `position`, or `None` if they
/// aren't all ASCII digits.
fn read_number(text: &[u8], position: usize, count: usize) -> Option<u32> {
    let mut number = 0;
    for offset in 0..count {
        let byte = byte_at(text, position + offset);
        if !byte.is_ascii_digit() {
            return None;
        }
        number = number * 10 + u32::from(byte - b'0');
    }
    Some(number)
}

/// Reads the date at the start of `text`, which should be `length` bytes long:
/// `YYYY-MM-DD`, `YYYY-Www-D` (ISO week and weekday), or both without dashes.
fn read_date(text: &[u8], length: usize, rules: IsoRules) -> Option<Date> {
    let year = read_number(text, 0, 4)? as i32;
    let mut position = 4;
    let has_dashes = byte_at(text, position) == b'-';
    if has_dashes {
        position += 1;
    }

    if byte_at(text, position) == b'W' {
        let week = read_number(text, position + 1, 2)?;
        position += 3;
        let mut weekday = 1; // a week without a day means its Monday
        if position < length {
            if has_dashes {
                if byte_at(text, position) != b'-' {
                    return None;
                }
                position += 1;
            }
            weekday = read_number(text, position, 1)?;
            position += 1;
        }
        if position != length && rules.refuses_text_after_date {
            return None;
        }
        return date_of_week(year, week, weekday);
    }

    let month = read_number(text, position, 2)?;
    position += 2;
    if has_dashes {
        if byte_at(text, position) != b'-' {
            return None;
        }
        position += 1;
    }
    let day = read_number(text, position, 2)?;
    position += 2;
    if position != length && rules.refuses_text_after_date {
        return None;
    }
    // Two digits are at most 99: `as u8` loses nothing.
    Date::new(year, month as u8, day as u8).ok()
}

/// Where the date ends and the separator of a `datetime` is: the date can be 7,
/// 8 or 10 bytes long. `None` if the text can't be one.
fn separator_position(text: &[u8]) -> Option<usize> {
    let length = text.len();
    if length == 7 {
        return Some(7);
    }
    if byte_at(text, 4) == b'-' {
        if byte_at(text, 5) != b'W' {
            return Some(10); // YYYY-MM-DD
        }
        if length < 8 {
            return None;
        }
        if length > 8 && byte_at(text, 8) == b'-' {
            if length == 9 {
                return None;
            }
            // "YYYY-Www-D", unless two digits follow the dash: then the dash
            // is the separator, and they are the hour.
            if length > 10 && byte_at(text, 10).is_ascii_digit() {
                return Some(8);
            }
            return Some(10);
        }
        return Some(8); // YYYY-Www
    }
    if byte_at(text, 4) != b'W' {
        return Some(8); // YYYYMMDD
    }
    // "YYYYWww" or "YYYYWwwd": count the digits that follow the week.
    let mut end_of_digits = 7;
    while end_of_digits < length && byte_at(text, end_of_digits).is_ascii_digit() {
        end_of_digits += 1;
    }
    if end_of_digits < 9 {
        Some(end_of_digits)
    } else if end_of_digits % 2 == 0 {
        Some(7) // the time's digits come in pairs
    } else {
        Some(8)
    }
}

/// A time as written, before checking it: the hour can be 24, or 99.
#[derive(Default)] // `Clock::default()` is all zeros
struct Clock {
    hour: u8,
    minute: u8,
    second: u8,
    microsecond: u32,
}

impl Clock {
    fn is_on_the_hour(&self) -> bool {
        self.minute == 0 && self.second == 0 && self.microsecond == 0
    }
}

/// Reads `HH[:MM[:SS[.ffffff]]]` (colons optional) between `start` and `end`.
///
/// Returns the clock, and whether something that isn't part of it follows in
/// `text`. `text` can go on past `end`, with the offset.
fn read_clock(text: &[u8], start: usize, end: usize, rules: IsoRules) -> Option<(Clock, bool)> {
    let mut parts = [0; 3]; // hour, minute, second
    let mut position = start;
    let mut has_colons = true;
    // `enumerate()` is Python's: the index together with each item.
    for (index, part) in parts.iter_mut().enumerate() {
        // `*part` is the item itself, to assign to it.
        *part = read_number(text, position, 2)? as u8;
        position += 2;
        let next = byte_at(text, position);
        position += 1;
        if index == 0 {
            has_colons = next == b':';
        }
        let is_decimal_mark = next == b'.' || next == b',';

        if position >= end {
            if is_decimal_mark && rules.refuses_empty_fraction {
                return None;
            }
            return Some((clock_of(parts, 0), next != 0));
        } else if has_colons && next == b':' {
            if index == 2 && rules.refuses_colon_after_seconds {
                return None;
            }
        } else if is_decimal_mark {
            if index < 2 && rules.refuses_fraction_without_seconds {
                return None;
            }
            break;
        } else if !has_colons {
            position -= 1; // that byte was the next part's first digit
        } else {
            return None;
        }
    }

    // The fraction of a second. Past six digits, the rest is dropped.
    let digit_count = (end - position).min(6);
    let mut microsecond = read_number(text, position, digit_count)?;
    position += digit_count;
    // "5" is half a second: fill up to six digits.
    for _ in digit_count..6 {
        microsecond *= 10;
    }
    while byte_at(text, position).is_ascii_digit() {
        position += 1;
    }
    Some((clock_of(parts, microsecond), byte_at(text, position) != 0))
}

fn clock_of(parts: [u8; 3], microsecond: u32) -> Clock {
    let [hour, minute, second] = parts; // unpacking, like Python's
    Clock {
        hour,
        minute,
        second,
        microsecond,
    }
}

/// Reads a time with its optional offset: `Z`, `+HH`, `-HH:MM:SS.ffffff`...
fn read_time_and_offset(text: &[u8], rules: IsoRules) -> Option<(Clock, Option<TimeZone>)> {
    // The offset starts at the first "Z", "+" or "-".
    let mut sign_position = 0;
    while sign_position < text.len() && !matches!(text[sign_position], b'Z' | b'+' | b'-') {
        sign_position += 1;
    }
    let (clock, has_leftover) = read_clock(text, 0, sign_position, rules)?;

    if sign_position == text.len() {
        if has_leftover {
            return None;
        }
        return Some((clock, None));
    }

    if text[sign_position] == b'Z' {
        let after_z = sign_position + 1;
        let ends_here = if rules.refuses_text_after_z {
            after_z == text.len()
        } else {
            byte_at(text, after_z) == 0
        };
        if !ends_here {
            return None;
        }
        let utc = TimeZone::new(0, None).ok()?;
        return Some((clock, Some(utc)));
    }

    let (offset, offset_has_leftover) = read_clock(text, sign_position + 1, text.len(), rules)?;
    if offset_has_leftover {
        return None;
    }
    let whole_seconds = i64::from(offset.hour) * 3600 + i64::from(offset.minute) * 60 + i64::from(offset.second);
    let mut microseconds = whole_seconds * 1_000_000;
    if whole_seconds != 0 || rules.keeps_offsets_under_a_second {
        microseconds += i64::from(offset.microsecond);
    }
    if text[sign_position] == b'-' {
        microseconds = -microseconds;
    }
    let time_zone = TimeZone::new(microseconds, None).ok()?;
    Some((clock, Some(time_zone)))
}

/// The date of an ISO week date. Week 1 is the one with January 4th in it, and
/// weekday 1 is Monday.
fn date_of_week(year: i32, week: u32, weekday: u32) -> Option<Date> {
    if year < 1 || !(1..=53).contains(&week) || !(1..=7).contains(&weekday) {
        return None;
    }
    let january_first = weekday_of_january_first(year);
    // A year has a 53rd week if it starts on a Thursday, or on a Wednesday
    // and is a leap year.
    let is_leap_year = days_in_month(year, 2) == 29;
    let has_week_53 = january_first == 3 || (january_first == 2 && is_leap_year);
    if week == 53 && !has_week_53 {
        return None;
    }

    // Days from January 1st to the Monday of week 1: from -3 to 3.
    let mut first_monday = -january_first;
    if january_first > 3 {
        first_monday += 7;
    }
    let mut day = first_monday + (week as i32 - 1) * 7 + (weekday as i32 - 1);

    // `day` counts from January 1st (which is 0): find its year and month.
    let mut year = year;
    if day < 0 {
        year -= 1;
        day += 31; // the last days of December
        return Date::new(year, 12, (day + 1) as u8).ok();
    }
    let mut month = 1;
    while day >= i32::from(days_in_month(year, month)) {
        day -= i32::from(days_in_month(year, month));
        month += 1;
        if month > 12 {
            month = 1;
            year += 1;
        }
    }
    Date::new(year, month, (day + 1) as u8).ok()
}

/// The weekday of January 1st: 0 for Monday, like Python's `date.weekday()`.
fn weekday_of_january_first(year: i32) -> i32 {
    let years_before = year - 1;
    let leap_days = years_before / 4 - years_before / 100 + years_before / 400;
    // January 1st of year 1 was a Monday.
    (years_before * 365 + leap_days) % 7
}

/// The next day, or `None` after the last day Python has.
fn day_after(date: Date) -> Option<Date> {
    if date.day < days_in_month(date.year, date.month) {
        Date::new(date.year, date.month, date.day + 1).ok()
    } else if date.month < 12 {
        Date::new(date.year, date.month + 1, 1).ok()
    } else {
        Date::new(date.year + 1, 1, 1).ok()
    }
}

/// What Python answers, checked against CPython 3.11 to 3.14 by hand. The
/// Python tests (`tests/unit/test_utils_dates.py`) compare many more texts.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Duration;

    const NEW: IsoRules = IsoRules::PYTHON_3_14;
    const OLD: IsoRules = IsoRules::PYTHON_3_11;
    const NO_OFFSET: Duration = Duration {
        days: 0,
        seconds: 0,
        microseconds: 0,
    };

    fn date(year: i32, month: u8, day: u8) -> Option<Date> {
        Date::new(year, month, day).ok()
    }

    fn time(hour: u8, minute: u8, second: u8, microsecond: u32) -> Option<Time> {
        Time::new(hour, minute, second, microsecond).ok()
    }

    #[test]
    fn week_dates_name_a_day_by_its_iso_week() {
        assert_eq!(date_from_isoformat("2012-W17-1", NEW), date(2012, 4, 23));
        assert_eq!(date_from_isoformat("2012W17", NEW), date(2012, 4, 23));
        assert_eq!(date_from_isoformat("2015-W01-1", NEW), date(2014, 12, 29));
        assert_eq!(date_from_isoformat("2015-W53-7", NEW), date(2016, 1, 3));
        assert_eq!(date_from_isoformat("2014-W53-1", NEW), None);
        assert_eq!(date_from_isoformat("9999-W52-7", NEW), None);
    }

    #[test]
    fn any_character_separates_date_and_time() {
        for text in ["2012-04-23 09:15", "2012-04-23x0915", "20120423é09:15", "2012W17-09:15"] {
            let found = datetime_from_isoformat(text, NEW).map(|moment| moment.time);
            assert_eq!(found, time(9, 15, 0, 0), "{text:?}");
        }
    }

    #[test]
    fn a_fraction_is_cut_to_microseconds() {
        assert_eq!(time_from_isoformat("T09:15:00,123456789", NEW), time(9, 15, 0, 123_456));
    }

    #[test]
    fn hour_24_is_midnight_only_where_python_says_so() {
        assert_eq!(time_from_isoformat("24:00", NEW), time(0, 0, 0, 0));
        assert_eq!(time_from_isoformat("24:00", OLD), None);
        assert_eq!(time_from_isoformat("24:01", NEW), None);
        let found = datetime_from_isoformat("2012-12-31T24:00", NEW).map(|moment| moment.date);
        assert_eq!(found, date(2013, 1, 1));
        assert_eq!(datetime_from_isoformat("2012-04-23T24:00", OLD), None);
    }

    #[test]
    fn newer_pythons_refuse_what_older_ones_let_through() {
        for text in ["10.5", "10:20:30:40"] {
            assert!(time_from_isoformat(text, OLD).is_some(), "{text:?}");
            assert_eq!(time_from_isoformat(text, NEW), None, "{text:?}");
        }
        assert!(date_from_isoformat("20120423ab", OLD).is_some());
        assert_eq!(date_from_isoformat("20120423ab", NEW), None);
    }

    #[test]
    fn an_offset_under_a_second_is_utc_on_older_pythons() {
        let offset = |rules| {
            let found = datetime_from_isoformat("2012-04-23T10+00:00:00.5", rules);
            found.and_then(|moment| moment.time_zone).map(|zone| zone.offset)
        };
        assert_eq!(offset(OLD), Some(NO_OFFSET));
        assert_eq!(offset(NEW), Duration::from_microseconds(500_000).ok());
    }
}
