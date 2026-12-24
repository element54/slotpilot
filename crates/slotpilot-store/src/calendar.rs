//! Days and months of the calendar where the track is, by the computer's
//! time zone, and the periods the statistics offer.

use std::fmt;
use std::str::FromStr;
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::results::utc_timestamp;

const DAY_S: i64 = 86_400;

/// A day of the calendar, counted from 1970-01-01; as text `2026-12-24`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(pub i64);

impl Day {
    /// The day `day` of `month` in `year`; days and months past the end
    /// run on into the next month and year.
    pub fn of(year: i64, month: i64, day: i64) -> Self {
        // A civil date to days (Howard Hinnant's algorithm).
        let year = year + (month - 1).div_euclid(12);
        let month = (month - 1).rem_euclid(12) + 1;
        let year = year - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let yoe = year.rem_euclid(400);
        let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Self(era * 146_097 + doe - 719_468)
    }

    /// Its year, month and day.
    pub fn civil(self) -> (i64, i64, i64) {
        // Days to a civil date (Howard Hinnant's algorithm).
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        (yoe + era * 400 + i64::from(month <= 2), month, day)
    }

    /// Its day of the week, 1 for Monday to 7 for Sunday.
    pub fn weekday(self) -> i64 {
        // 1970-01-01 was a Thursday.
        (self.0 + 3).rem_euclid(7) + 1
    }

    /// Its month, counted from January of the year 0.
    pub(crate) fn month(self) -> i64 {
        let (year, month, _) = self.civil();
        year * 12 + month - 1
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.civil();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

impl FromStr for Day {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let mut parts = text.splitn(3, '-').map(str::parse::<i64>);
        let mut part = || parts.next().and_then(Result::ok).ok_or(());
        let day = Self::of(part()?, part()?, part()?);
        (day.to_string() == text).then_some(day).ok_or(())
    }
}

impl Serialize for Day {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// The time of day where the track is. Times are Unix seconds.
pub struct LocalTime(Box<dyn Fn(i64) -> i64>);

impl LocalTime {
    /// By the computer's time zone (the C library's, through SQLite);
    /// without one, UTC.
    pub fn of_this_computer() -> Self {
        let connection = rusqlite::Connection::open_in_memory();
        Self(Box::new(move |at| {
            let Ok(connection) = &connection else {
                return 0;
            };
            connection
                .prepare_cached("SELECT unixepoch(?1, 'unixepoch', 'localtime') - ?1")
                .and_then(|mut offset| offset.query_row([at], |row| row.get(0)))
                .unwrap_or(0)
        }))
    }

    /// By `offset`, which says how many seconds local time is ahead of UTC
    /// at a time.
    pub fn by(offset: impl Fn(i64) -> i64 + 'static) -> Self {
        Self(Box::new(offset))
    }

    pub fn day(&self, at: i64) -> Day {
        Day(at.saturating_add((self.0)(at)).div_euclid(DAY_S))
    }

    /// When `day` begins: at midnight, or where the clocks skip that, when
    /// they do.
    pub fn begins(&self, day: Day) -> i64 {
        let midnight = day.0 * DAY_S;
        let before = midnight - (self.0)(midnight - DAY_S);
        let after = midnight - (self.0)(midnight + DAY_S);
        let is_midnight = |at: &i64| at + (self.0)(*at) == midnight;
        [before.min(after), before.max(after)]
            .into_iter()
            .find(is_midnight)
            .unwrap_or(before.max(after))
    }

    /// The day of each of many times, asked for in any order.
    pub(crate) fn days(&self) -> Days<'_> {
        Days {
            time: self,
            offsets: Default::default(),
        }
    }
}

/// Tells the days of many times, asking for the time zone only once a day
/// (in UTC) unless the clocks change on it.
pub(crate) struct Days<'a> {
    time: &'a LocalTime,
    offsets: std::collections::HashMap<i64, Option<i64>>,
}

impl Days<'_> {
    pub fn day(&mut self, at: i64) -> Day {
        Day(self.local(at).div_euclid(DAY_S))
    }

    /// The hour of the day, 0 to 23.
    pub fn hour(&mut self, at: i64) -> i64 {
        self.local(at).rem_euclid(DAY_S) / 3_600
    }

    /// Local time as if it were UTC.
    fn local(&mut self, at: i64) -> i64 {
        let utc_day = at.div_euclid(DAY_S);
        let offset = *self.offsets.entry(utc_day).or_insert_with(|| {
            let begins = utc_day.saturating_mul(DAY_S);
            let offset = (self.time.0)(begins);
            (offset == (self.time.0)(begins.saturating_add(DAY_S - 1))).then_some(offset)
        });
        at.saturating_add(offset.unwrap_or_else(|| (self.time.0)(at)))
    }
}

/// `at` in Unix seconds as results keep their start: `2026-12-24T18:00:00Z`.
pub(crate) fn utc_text(at: i64) -> String {
    utc_timestamp(UNIX_EPOCH + Duration::from_secs(at.try_into().unwrap_or(0)))
}

/// The periods the statistics offer by name, by the calendar where the
/// track is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsPeriod))]
#[serde(rename_all = "snake_case")]
pub enum Period {
    ThisMonth,
    LastMonth,
    ThisYear,
    LastYear,
    /// From this day a year ago on.
    #[serde(rename = "last_12_months")]
    Last12Months,
}

impl Period {
    /// Its first day, and the day after its last unless it still runs.
    pub fn days(self, today: Day) -> (Day, Option<Day>) {
        let (year, month, day) = today.civil();
        match self {
            Self::ThisMonth => (Day::of(year, month, 1), None),
            Self::LastMonth => (Day::of(year, month - 1, 1), Some(Day::of(year, month, 1))),
            Self::ThisYear => (Day::of(year, 1, 1), None),
            Self::LastYear => (Day::of(year - 1, 1, 1), Some(Day::of(year, 1, 1))),
            Self::Last12Months => (Day::of(year - 1, month, day), None),
        }
    }

    /// The first day of the period to compare it with, and the day after
    /// its last: the month or year before, of one still running as many
    /// days as have begun (but no more than it has); for the last 12
    /// months as many days before.
    pub fn days_before(self, today: Day) -> (Day, Day) {
        let (first, end) = self.days(today);
        let (year, month, _) = first.civil();
        let before = match self {
            Self::ThisMonth | Self::LastMonth => Day::of(year, month - 1, 1),
            Self::ThisYear | Self::LastYear => Day::of(year - 1, 1, 1),
            Self::Last12Months => Day(first.0 - (today.0 + 1 - first.0)),
        };
        let end = match end {
            Some(_) => first,
            None => Day(before.0 + today.0 + 1 - first.0).min(first),
        };
        (before, end)
    }

    /// When it begins, and ends unless it still runs, at `now`: in UTC as
    /// results keep their start.
    pub fn instants(self, now: i64, time: &LocalTime) -> (String, Option<String>) {
        let (first, end) = self.days(time.day(now));
        let begins = |day| utc_text(time.begins(day));
        (begins(first), end.map(begins))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::lap_log::utc_millis;

    pub(crate) fn at(text: &str) -> i64 {
        utc_millis(text).unwrap() / 1_000
    }

    pub(crate) fn day(text: &str) -> Day {
        text.parse().unwrap()
    }

    /// Central European time with its summer time.
    pub(crate) fn berlin() -> LocalTime {
        LocalTime::by(|at| {
            let (year, _, _) = Day(at.div_euclid(DAY_S)).civil();
            let last_sunday = |month: i64| {
                let last = Day::of(year, month + 1, 0).0;
                // 1970-01-01 was a Thursday.
                (last - (last + 4).rem_euclid(7)) * DAY_S + 3_600
            };
            if (last_sunday(3)..last_sunday(10)).contains(&at) {
                7_200
            } else {
                3_600
            }
        })
    }

    #[test]
    fn days_and_dates_agree() {
        assert_eq!(Day::of(1970, 1, 1), Day(0));
        assert_eq!(Day::of(2028, 2, 29).to_string(), "2028-02-29");
        assert_eq!(Day::of(2026, 13, 1).to_string(), "2027-01-01");
        assert_eq!(Day::of(2026, 0, 31).to_string(), "2025-12-31");
        assert_eq!(Day::of(2027, 2, 29).to_string(), "2027-03-01");
        for number in (-200_000..200_000).step_by(17) {
            let (year, month, date) = Day(number).civil();
            assert_eq!(Day::of(year, month, date), Day(number));
        }
        assert_eq!("2026-12-24".parse(), Ok(Day::of(2026, 12, 24)));
        for wrong in ["2026-02-30", "2026-2-3", "today", "", "2026-12"] {
            assert_eq!(wrong.parse::<Day>(), Err(()), "{wrong}");
        }
    }

    #[test]
    fn a_day_goes_from_midnight_to_midnight_of_local_time() {
        let time = berlin();
        assert_eq!(time.day(at("2026-01-31T22:59:59Z")), day("2026-01-31"));
        assert_eq!(time.day(at("2026-01-31T23:00:00Z")), day("2026-02-01"));
        assert_eq!(time.day(at("2026-07-31T21:59:59Z")), day("2026-07-31"));
        assert_eq!(time.day(at("2026-07-31T22:00:00Z")), day("2026-08-01"));
        // The clocks change on 2026-03-29 and 2026-10-25.
        for (date, begins) in [
            ("2026-03-29", "2026-03-28T23:00:00Z"),
            ("2026-03-30", "2026-03-29T22:00:00Z"),
            ("2026-10-25", "2026-10-24T22:00:00Z"),
            ("2026-10-26", "2026-10-25T23:00:00Z"),
        ] {
            assert_eq!(time.begins(day(date)), at(begins), "{date}");
        }
        let mut days = time.days();
        for hour in 0..24 * 400 {
            let at = at("2026-01-01T00:30:00Z") + hour * 3_600;
            assert_eq!(days.day(at), time.day(at));
        }
    }

    #[test]
    fn weekdays_and_hours_go_by_the_calendar_and_the_clocks_there() {
        // Thursday, Christmas Eve 2026; the epoch; a Sunday before it.
        assert_eq!(day("2026-12-24").weekday(), 4);
        assert_eq!(day("1970-01-01").weekday(), 4);
        assert_eq!(day("1969-12-28").weekday(), 7);
        let time = berlin();
        let mut days = time.days();
        for (instant, hour) in [
            ("2026-12-24T18:59:59Z", 19),
            ("2026-12-24T23:00:00Z", 0),
            // The clocks go from 2 to 3 and back from 3 to 2.
            ("2026-03-29T00:59:59Z", 1),
            ("2026-03-29T01:00:00Z", 3),
            ("2026-10-25T00:30:00Z", 2),
            ("2026-10-25T01:30:00Z", 2),
        ] {
            assert_eq!(days.hour(at(instant)), hour, "{instant}");
        }
    }

    #[test]
    fn a_day_whose_midnight_is_skipped_or_there_twice_begins_once() {
        let change = at("2026-03-29T03:00:00Z");
        let forward = LocalTime::by(move |at| if at < change { -10_800 } else { -7_200 });
        assert_eq!(forward.begins(day("2026-03-29")), change);
        assert_eq!(forward.day(change - 1), day("2026-03-28"));
        assert_eq!(forward.day(change), day("2026-03-29"));
        let back = LocalTime::by(move |at| if at < change { -7_200 } else { -10_800 });
        assert_eq!(back.begins(day("2026-03-29")), change - 3_600);
    }

    #[test]
    fn this_computer_has_a_time_zone() {
        let time = LocalTime::of_this_computer();
        let noon = at("2026-06-15T12:00:00Z");
        let begins = time.begins(time.day(noon));
        assert!((noon - begins).abs() <= 86_400);
        assert_eq!(time.day(begins), time.day(noon));
        assert_ne!(time.day(begins - 1), time.day(noon));
    }

    #[test]
    fn periods_follow_the_calendar() {
        let days = |period: Period, today: &str| {
            let (first, end) = period.days(day(today));
            let before = period.days_before(day(today));
            (
                first.to_string(),
                end.map_or("-".to_owned(), |end| end.to_string()),
                before.0.to_string(),
                before.1.to_string(),
            )
        };
        let expect = |a: &str, b: &str, c: &str, d: &str| {
            (a.to_owned(), b.to_owned(), c.to_owned(), d.to_owned())
        };
        for (period, today, expected) in [
            (
                Period::ThisMonth,
                "2026-12-24",
                expect("2026-12-01", "-", "2026-11-01", "2026-11-25"),
            ),
            // February has fewer days than have begun in March.
            (
                Period::ThisMonth,
                "2027-03-31",
                expect("2027-03-01", "-", "2027-02-01", "2027-03-01"),
            ),
            (
                Period::ThisMonth,
                "2028-03-29",
                expect("2028-03-01", "-", "2028-02-01", "2028-03-01"),
            ),
            (
                Period::ThisMonth,
                "2027-01-01",
                expect("2027-01-01", "-", "2026-12-01", "2026-12-02"),
            ),
            (
                Period::LastMonth,
                "2027-01-31",
                expect("2026-12-01", "2027-01-01", "2026-11-01", "2026-12-01"),
            ),
            // 31 + 29 days, of a year without a leap day to 1 March.
            (
                Period::ThisYear,
                "2028-02-29",
                expect("2028-01-01", "-", "2027-01-01", "2027-03-02"),
            ),
            (
                Period::ThisYear,
                "2028-12-31",
                expect("2028-01-01", "-", "2027-01-01", "2028-01-01"),
            ),
            (
                Period::LastYear,
                "2026-12-24",
                expect("2025-01-01", "2026-01-01", "2024-01-01", "2025-01-01"),
            ),
            // 2025-12-24 to 2026-12-24 are 366 days.
            (
                Period::Last12Months,
                "2026-12-24",
                expect("2025-12-24", "-", "2024-12-23", "2025-12-24"),
            ),
            (
                Period::Last12Months,
                "2028-02-29",
                expect("2027-03-01", "-", "2026-02-28", "2027-03-01"),
            ),
        ] {
            assert_eq!(days(period, today), expected, "{period:?} on {today}");
        }
    }

    #[test]
    fn periods_begin_at_local_midnight() {
        let instants = |period: Period, now: &str| period.instants(at(now), &berlin());
        let expect = |a: &str, b: Option<&str>| (a.to_owned(), b.map(str::to_owned));
        // Already the first of July there.
        assert_eq!(
            instants(Period::LastMonth, "2026-06-30T22:30:00Z"),
            expect("2026-05-31T22:00:00Z", Some("2026-06-30T22:00:00Z"))
        );
        assert_eq!(
            instants(Period::ThisMonth, "2026-10-31T12:00:00Z"),
            expect("2026-09-30T22:00:00Z", None)
        );
        assert_eq!(
            instants(Period::LastYear, "2026-07-01T12:00:00Z"),
            expect("2024-12-31T23:00:00Z", Some("2025-12-31T23:00:00Z"))
        );
    }

    #[test]
    fn periods_are_named_as_the_api_does() {
        let named = |period| serde_json::to_value(period).unwrap();
        assert_eq!(named(Period::ThisMonth), "this_month");
        assert_eq!(named(Period::Last12Months), "last_12_months");
    }
}
