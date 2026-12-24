//! Dates and times as other programs keep them: local, without a zone. The
//! types say so; turning them into points in time is for whoever knows the
//! zone the track was in.

use std::fmt;

const DAY_MS: i64 = 86_400_000;

/// A day of the calendar where the track is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalDate {
    year: i32,
    month: u8,
    day: u8,
}

impl LocalDate {
    /// The day, if there is one like that between the years 1900 and 2200:
    /// others are no days somebody raced on.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let date = Self { year, month, day };
        ((1900..2200).contains(&year)
            && (1..=12).contains(&month)
            && (1..=31).contains(&day)
            && Self::from_day_number(date.day_number()) == Some(date))
        .then_some(date)
    }

    pub fn year(self) -> i32 {
        self.year
    }

    pub fn month(self) -> u8 {
        self.month
    }

    pub fn day(self) -> u8 {
        self.day
    }

    /// Days since 1 January of the year 1, which is day 1.
    pub(crate) fn day_number(self) -> i64 {
        // Years begin in March, so a leap day is the last of its year.
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let month = (i64::from(self.month) + 9) % 12;
        year * 365 + year / 4 - year / 100
            + year / 400
            + (month * 306 + 5) / 10
            + i64::from(self.day)
            - 306
    }

    pub(crate) fn from_day_number(number: i64) -> Option<Self> {
        if !(693_000..804_000).contains(&number) {
            return None;
        }
        let days = number + 305;
        let era = days / 146_097;
        let of_era = days % 146_097;
        let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month = (5 * of_year + 2) / 153;
        let day = of_year - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Some(Self {
            year: i32::try_from(year).ok()?,
            month: u8::try_from(month).ok()?,
            day: u8::try_from(day).ok()?,
        })
    }

    /// Reads `20140517`.
    pub(crate) fn from_digits(text: &str) -> Option<Self> {
        if text.len() != 8 || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Self::new(
            text[..4].parse().ok()?,
            text[4..6].parse().ok()?,
            text[6..].parse().ok()?,
        )
    }

    /// Reads `17.05.2014`.
    pub(crate) fn from_german(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('.');
        let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        Self::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
    }
}

impl fmt::Display for LocalDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// A date and time of day where the track is, without a zone. Around the
/// change to and from summer time it can be ambiguous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalDateTime {
    date: LocalDate,
    ms: u32,
}

impl LocalDateTime {
    /// `ms`: milliseconds since midnight.
    pub fn new(date: LocalDate, ms: u32) -> Option<Self> {
        (i64::from(ms) < DAY_MS).then_some(Self { date, ms })
    }

    pub fn date(self) -> LocalDate {
        self.date
    }

    /// Milliseconds since midnight.
    pub fn ms_of_day(self) -> u32 {
        self.ms
    }

    /// Without the parts of a second, which only some sources keep.
    pub fn to_second(self) -> Self {
        Self {
            ms: self.ms / 1000 * 1000,
            ..self
        }
    }

    /// Milliseconds from `earlier` until this, by the clock on the wall.
    pub fn ms_since(self, earlier: Self) -> i64 {
        (self.date.day_number() - earlier.date.day_number()) * DAY_MS + i64::from(self.ms)
            - i64::from(earlier.ms)
    }

    pub fn minus_ms(self, ms: u64) -> Option<Self> {
        let at = i64::from(self.ms).checked_sub(i64::try_from(ms).ok()?)?;
        Some(Self {
            date: LocalDate::from_day_number(
                self.date.day_number().checked_add(at.div_euclid(DAY_MS))?,
            )?,
            ms: u32::try_from(at.rem_euclid(DAY_MS)).ok()?,
        })
    }

    /// The first moment from `self` on, up to 12 hours back, at which the
    /// clock shows `ms`.
    pub(crate) fn next_at(self, ms: u32) -> Option<Self> {
        let back = i64::from(ms) - i64::from(self.ms) < -DAY_MS / 2;
        let number = self.date.day_number() + i64::from(back);
        Self::new(LocalDate::from_day_number(number)?, ms)
    }
}

impl fmt::Display for LocalDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.ms / 1000;
        write!(
            f,
            "{}T{:02}:{:02}:{:02}",
            self.date,
            s / 3600,
            s / 60 % 60,
            s % 60
        )
    }
}

/// Milliseconds since midnight from `184111`.
pub(crate) fn time_from_digits(text: &str) -> Option<u32> {
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    clock(&text[..2], &text[2..4], &text[4..])
}

/// Milliseconds since midnight from `18:41:11.250`.
pub(crate) fn time_from_clock(text: &str) -> Option<u32> {
    let mut parts = text.trim().splitn(3, ':');
    let (h, m, rest) = (parts.next()?, parts.next()?, parts.next()?);
    let (s, part) = rest.split_once('.').unwrap_or((rest, "0"));
    if part.is_empty() || part.len() > 3 {
        return None;
    }
    let scale = [100, 10, 1][part.len() - 1];
    Some(clock(h, m, s)? + part.parse::<u16>().ok().map(u32::from)? * scale)
}

fn clock(h: &str, m: &str, s: &str) -> Option<u32> {
    let (h, m, s): (u8, u8, u8) = (h.parse().ok()?, m.parse().ok()?, s.parse().ok()?);
    (h < 24 && m < 60 && s < 60)
        .then(|| (u32::from(h) * 3600 + u32::from(m) * 60 + u32::from(s)) * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, time: &str) -> LocalDateTime {
        LocalDateTime::new(
            LocalDate::from_digits(text).unwrap(),
            time_from_digits(time).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn day_numbers_go_both_ways() {
        let first = LocalDate::new(1900, 1, 1).unwrap();
        assert_eq!(first.day_number(), 693_596);
        assert_eq!(LocalDate::new(1970, 1, 1).unwrap().day_number(), 719_163);
        let mut before = first;
        for number in 693_597..803_000 {
            let date = LocalDate::from_day_number(number).unwrap();
            assert_eq!(date.day_number(), number);
            assert!(date > before);
            before = date;
        }
    }

    #[test]
    fn only_days_that_exist_are_days() {
        assert!(LocalDate::new(2024, 2, 29).is_some());
        assert!(LocalDate::new(2023, 2, 29).is_none());
        assert!(LocalDate::new(2100, 2, 29).is_none());
        assert!(LocalDate::new(2023, 0, 1).is_none());
        assert!(LocalDate::new(1899, 12, 31).is_none());
        assert!(LocalDate::from_digits("2023123").is_none());
        assert!(LocalDate::from_digits("2023é123").is_none());
        assert_eq!(
            LocalDate::from_german("5.7.2023"),
            LocalDate::new(2023, 7, 5)
        );
        assert!(LocalDate::from_german("5.7.2023.1").is_none());
        assert!(LocalDate::from_german("").is_none());
    }

    #[test]
    fn times_are_read_from_digits_and_clocks() {
        assert_eq!(time_from_digits("184111"), Some(67_271_000));
        assert_eq!(time_from_digits("246060"), None);
        assert_eq!(time_from_clock("18:41:11.250"), Some(67_271_250));
        assert_eq!(time_from_clock("18:41:11.5"), Some(67_271_500));
        assert_eq!(time_from_clock("18:41:11"), Some(67_271_000));
        assert_eq!(time_from_clock("18:41:11."), None);
        assert_eq!(time_from_clock("18:41"), None);
        assert_eq!(time_from_clock("-1:00:00"), None);
    }

    #[test]
    fn going_back_crosses_midnight_and_the_year() {
        let new_year = at("20240101", "000500");
        assert_eq!(new_year.minus_ms(600_000), Some(at("20231231", "235500")));
        assert_eq!(new_year.ms_since(at("20231231", "235500")), 600_000);
        assert_eq!(new_year.minus_ms(u64::MAX), None);
        assert_eq!(new_year.to_string(), "2024-01-01T00:05:00");
    }

    #[test]
    fn a_clock_after_midnight_is_the_next_day() {
        let evening = at("20231231", "235500");
        assert_eq!(evening.next_at(60_000), Some(at("20240101", "000100")));
        // A little earlier is the same day: clocks are set.
        assert_eq!(evening.next_at(86_000_000).unwrap().date(), evening.date());
    }
}
