//! Dates and times, like Python's `datetime`: only what reading them needs.
//!
//! Each `new()` checks the values as Python does, so a value of these types
//! is always a real day or moment.

use crate::{Duration, Error};

/// Like Python's `datetime.date`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Date {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

/// Like Python's `datetime.time`, without a time zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub microsecond: u32,
}

/// Like Python's `datetime.datetime`.
///
/// `Option<TimeZone>` is Rust's "`TimeZone` or `None`".
#[derive(Debug, Clone, PartialEq)]
pub struct DateTime {
    pub date: Date,
    pub time: Time,
    pub time_zone: Option<TimeZone>,
}

/// A fixed distance from UTC, like Python's `datetime.timezone`.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeZone {
    /// Always less than a day, forwards or backwards.
    pub offset: Duration,
    /// The name Django's `get_fixed_timezone()` gives it (`"+0230"`), or
    /// `None` for a zone Python names itself.
    pub name: Option<String>,
}

impl Date {
    /// The day, or an error if there is no such day (`2012-04-31`).
    pub fn new(year: i32, month: u8, day: u8) -> Result<Date, Error> {
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
            return Err(Error::DateOutOfRange);
        }
        if day < 1 || day > days_in_month(year, month) {
            return Err(Error::DateOutOfRange);
        }
        Ok(Date { year, month, day })
    }
}

impl Time {
    /// The time of day, or an error if there is no such time (`09:15:90`).
    pub fn new(hour: u8, minute: u8, second: u8, microsecond: u32) -> Result<Time, Error> {
        if hour > 23 || minute > 59 || second > 59 || microsecond > 999_999 {
            return Err(Error::TimeOutOfRange);
        }
        Ok(Time {
            hour,
            minute,
            second,
            microsecond,
        })
    }
}

impl TimeZone {
    /// The zone that far from UTC, or an error from a whole day on.
    pub fn new(offset_microseconds: i64, name: Option<String>) -> Result<TimeZone, Error> {
        const MICROSECONDS_PER_DAY: i64 = 24 * 60 * 60 * 1_000_000;
        if offset_microseconds.abs() >= MICROSECONDS_PER_DAY {
            return Err(Error::OffsetOutOfRange);
        }
        Ok(TimeZone {
            offset: Duration::from_microseconds(i128::from(offset_microseconds))?,
            name,
        })
    }
}

/// February has a day more in leap years: every fourth, except most centuries.
pub(crate) fn days_in_month(year: i32, month: u8) -> u8 {
    let is_leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        2 if is_leap_year => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
