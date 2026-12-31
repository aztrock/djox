//! Durations, and writing them as text: Django's `django/utils/duration.py`.

use crate::Error;

const MICROSECONDS_PER_SECOND: i128 = 1_000_000;
const MICROSECONDS_PER_DAY: i128 = 24 * 60 * 60 * MICROSECONDS_PER_SECOND;
/// Python's limit for a `timedelta`, in days.
const MAX_DAYS: i128 = 999_999_999;

/// A length of time, kept like Python's `timedelta`: only `days` can be
/// negative. Minus one second is `days: -1, seconds: 86399`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Duration {
    pub days: i64,
    /// From 0 to 86,399.
    pub seconds: i64,
    /// From 0 to 999,999.
    pub microseconds: i64,
}

impl Duration {
    /// The duration of that many microseconds, or an error past Python's limits.
    ///
    /// `i128` is an integer of 128 bits: the longest duration has more
    /// microseconds than the usual 64 bits can count.
    pub fn from_microseconds(total: i128) -> Result<Duration, Error> {
        // `div_euclid` and `rem_euclid` round down, like Python's `//` and `%`.
        // Rust's own `/` and `%` round towards zero, wrong for negative durations.
        let days = total.div_euclid(MICROSECONDS_PER_DAY);
        let rest_of_day = total.rem_euclid(MICROSECONDS_PER_DAY);
        if days.abs() > MAX_DAYS {
            return Err(Error::DurationOutOfRange);
        }
        Ok(Duration {
            days: days as i64,
            seconds: (rest_of_day / MICROSECONDS_PER_SECOND) as i64,
            microseconds: (rest_of_day % MICROSECONDS_PER_SECOND) as i64,
        })
    }

    /// The hours, minutes and seconds inside `seconds`.
    fn clock(&self) -> (i64, i64, i64) {
        (self.seconds / 3600, self.seconds / 60 % 60, self.seconds % 60)
    }
}

/// `"1 01:03:05.012345"`: like Python's `str(timedelta)`, without English words.
pub fn duration_string(duration: Duration) -> String {
    let (hours, minutes, seconds) = duration.clock();
    // `{hours:02}` pads with zeros to two digits, like Python's `f"{hours:02d}"`.
    let mut text = format!("{hours:02}:{minutes:02}:{seconds:02}");
    if duration.days != 0 {
        text = format!("{} {text}", duration.days);
    }
    if duration.microseconds != 0 {
        text.push_str(&format!(".{:06}", duration.microseconds));
    }
    text
}

/// `"P1DT01H03M05S"`: the ISO 8601 way to write a duration. A negative one
/// starts with a minus sign: `"-P1DT01H03M05S"`.
///
/// Fails like Python for the few durations whose opposite is past the limits.
pub fn duration_iso_string(duration: Duration) -> Result<String, Error> {
    let mut sign = "";
    let mut positive = duration;
    if duration.days < 0 {
        sign = "-";
        // The `?` returns the error now, like letting an exception propagate.
        positive = Duration::from_microseconds(-duration_microseconds(duration))?;
    }
    let (hours, minutes, seconds) = positive.clock();
    let mut fraction = String::new();
    if positive.microseconds != 0 {
        fraction = format!(".{:06}", positive.microseconds);
    }
    let days = positive.days;
    Ok(format!(
        "{sign}P{days}DT{hours:02}H{minutes:02}M{seconds:02}{fraction}S"
    ))
}

/// The whole duration, counted in microseconds.
pub fn duration_microseconds(duration: Duration) -> i128 {
    // `i128::from` widens a 64-bit number, which never loses anything.
    i128::from(duration.days) * MICROSECONDS_PER_DAY
        + i128::from(duration.seconds) * MICROSECONDS_PER_SECOND
        + i128::from(duration.microseconds)
}

/// Django's tests for this file (`utils_tests.test_duration`), in Rust. The
/// comment on each says which class it comes from. The same tests also run
/// from Python, in `tests/django_suite/utils_tests`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dateparse::parse_duration;

    /// The test's durations are written in seconds and microseconds.
    fn duration(seconds: i128, microseconds: i128) -> Duration {
        Duration::from_microseconds(seconds * MICROSECONDS_PER_SECOND + microseconds).unwrap()
    }

    const DAY: i128 = 86_400;
    /// One hour, three minutes and five seconds, the duration most tests use.
    const CLOCK: i128 = 3_785;

    // TestDurationString
    #[test]
    fn a_duration_is_written_as_days_and_a_clock() {
        assert_eq!(duration_string(duration(CLOCK, 0)), "01:03:05");
        assert_eq!(duration_string(duration(DAY + CLOCK, 0)), "1 01:03:05");
        assert_eq!(duration_string(duration(CLOCK, 12_345)), "01:03:05.012345");
        assert_eq!(duration_string(duration(-DAY + CLOCK, 0)), "-1 01:03:05");
    }

    // TestParseDurationRoundtrip, TestParseISODurationRoundtrip
    #[test]
    fn a_written_duration_can_be_read_back() {
        let durations = [
            duration(CLOCK, 0),
            duration(DAY + CLOCK, 0),
            duration(CLOCK, 12_345),
            duration(-DAY + CLOCK, 0),
        ];
        for original in durations {
            assert_eq!(parse_duration(&duration_string(original)), Ok(Some(original)));
            let iso_text = duration_iso_string(original).unwrap();
            assert_eq!(parse_duration(&iso_text), Ok(Some(original)));
        }
    }

    // TestISODurationString
    #[test]
    fn a_duration_is_written_the_iso_way() {
        let written = |original| duration_iso_string(original).unwrap();
        assert_eq!(written(duration(CLOCK, 0)), "P0DT01H03M05S");
        assert_eq!(written(duration(DAY + CLOCK, 0)), "P1DT01H03M05S");
        assert_eq!(written(duration(CLOCK, 12_345)), "P0DT01H03M05.012345S");
        assert_eq!(written(duration(-DAY - CLOCK, 0)), "-P1DT01H03M05S");
    }

    // TestDurationMicroseconds
    #[test]
    fn microseconds_are_counted_exactly_up_to_the_limits() {
        let longest = (MAX_DAYS + 1) * MICROSECONDS_PER_DAY - 1;
        let shortest = -MAX_DAYS * MICROSECONDS_PER_DAY;
        for microseconds in [longest, shortest, 1, -1, 8_999_999_999_999_999] {
            let original = Duration::from_microseconds(microseconds).unwrap();
            assert_eq!(duration_microseconds(original), microseconds);
        }
    }

    // Not in Django's tests: Python itself refuses these.
    #[test]
    fn a_duration_past_the_limits_is_an_error() {
        let too_long = (MAX_DAYS + 1) * MICROSECONDS_PER_DAY;
        let too_short = -MAX_DAYS * MICROSECONDS_PER_DAY - 1;
        assert_eq!(Duration::from_microseconds(too_long), Err(Error::DurationOutOfRange));
        assert_eq!(Duration::from_microseconds(too_short), Err(Error::DurationOutOfRange));
    }
}
