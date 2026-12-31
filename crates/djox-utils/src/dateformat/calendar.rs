//! The calendar sums the specifiers need: what Python's `weekday()`,
//! `timetuple().tm_yday` and `isocalendar()` answer.

use crate::Date;
use crate::datetime::days_in_month;

/// Days from 1970-01-01 to `date`, negative before it.
pub(crate) fn days_since_1970(date: Date) -> i64 {
    // Counting years from March puts the leap day last, so the months before
    // a date always take the same days (Howard Hinnant's `days_from_civil`).
    let month = i64::from(date.month);
    let year = i64::from(date.year) - i64::from(month <= 2);
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(date.day) - 1;
    let days_before_year = year * 365 + year / 4 - year / 100 + year / 400;
    // 719,468 days go from 0000-03-01 to 1970-01-01.
    days_before_year + day_of_year - 719_468
}

/// 0 for Monday to 6 for Sunday, like Python's `date.weekday()`.
pub(crate) fn weekday(date: Date) -> u8 {
    // 1970-01-01 was a Thursday. `rem_euclid` is Python's `%`: never negative.
    (days_since_1970(date) + 3).rem_euclid(7) as u8
}

/// 1 for January 1st, up to 365 or 366.
pub(crate) fn day_of_year(date: Date) -> u16 {
    let mut days = u16::from(date.day);
    for month in 1..date.month {
        days += u16::from(days_in_month(date.year, month));
    }
    days
}

/// The year and week number of ISO 8601, where weeks start on Monday and
/// belong to the year their Thursday is in.
pub(crate) fn iso_year_and_week(date: Date) -> (i32, u16) {
    let thursday = i32::from(day_of_year(date)) - i32::from(weekday(date)) + 3;
    let mut year = date.year;
    let mut thursday_of_year = thursday;
    if thursday < 1 {
        year -= 1;
        thursday_of_year += days_in_year(year);
    } else if thursday > days_in_year(year) {
        thursday_of_year -= days_in_year(year);
        year += 1;
    }
    (year, ((thursday_of_year - 1) / 7 + 1) as u16)
}

fn days_in_year(year: i32) -> i32 {
    let last_day = Date {
        year,
        month: 12,
        day: 31,
    };
    i32::from(day_of_year(last_day))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }

    #[test]
    fn weekdays_start_on_monday_like_pythons() {
        assert_eq!(weekday(date(1970, 1, 1)), 3);
        assert_eq!(weekday(date(1, 1, 1)), 0);
        assert_eq!(weekday(date(2026, 12, 30)), 2);
        assert_eq!(days_since_1970(date(1969, 12, 31)), -1);
    }

    #[test]
    fn the_first_days_of_a_year_can_belong_to_the_last_week_of_the_one_before() {
        assert_eq!(iso_year_and_week(date(2021, 1, 3)), (2020, 53));
        assert_eq!(iso_year_and_week(date(2021, 1, 4)), (2021, 1));
        assert_eq!(iso_year_and_week(date(2024, 12, 30)), (2025, 1));
        assert_eq!(iso_year_and_week(date(1, 1, 1)), (1, 1));
        assert_eq!(iso_year_and_week(date(9999, 12, 31)), (9999, 52));
    }
}
