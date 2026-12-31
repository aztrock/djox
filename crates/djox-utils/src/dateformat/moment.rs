//! What a format string writes: a date, a time, or both, and the time zone
//! they are read in. Plain data, so whoever calls decides where it comes from.

use crate::{Date, Time};

/// A date and time to write. `Option<Date>` is Rust's "`Date` or `None`".
#[derive(Debug, Clone, PartialEq)] // written for us: a debug print, `.clone()` and `==`
pub struct Moment {
    /// `None` for a time of day alone, like Python's `datetime.time`.
    pub date: Option<Date>,
    /// `None` for a day alone, like Python's `datetime.date`.
    pub time: Option<Time>,
    /// `None` when there is no saying: the zone specifiers then write nothing,
    /// as Django does for a clock time that happens twice or never.
    pub time_zone: Option<TimeZoneAtMoment>,
}

/// What a time zone says about one moment. It is not the zone itself: daylight
/// saving changes these values during the year.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeZoneAtMoment {
    /// Seconds ahead of UTC (negative to the west).
    pub offset_seconds: i32,
    /// Its short name, like `"CET"` or `"+0230"`.
    pub name: String,
    /// Whether the clocks are moved forward for the summer.
    pub is_daylight_saving: bool,
    /// Whether the value carries this zone itself (an "aware" `datetime`),
    /// rather than being read in a default one. `e`, `c` and `U` only use a
    /// zone that belongs to the value.
    pub belongs_to_value: bool,
}
