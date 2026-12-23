//! A driver's birth date: optional, and only for telling drivers of the
//! same name apart. The full date is for race control alone; whatever is
//! public gets at most the year (`namesakes.rs`).

use std::fmt;
use std::time::SystemTime;

use crate::results::utc_timestamp;

/// The earliest year a birth date may have.
pub const MIN_BIRTH_YEAR: i32 = 1900;

/// A real calendar date from [`MIN_BIRTH_YEAR`] on, as ISO text
/// (`1987-05-03`).
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct BirthDate(String);

impl BirthDate {
    /// The date `text` gives as `YYYY-MM-DD`, if it is one a driver may
    /// have at `now`: real, not before 1900 and not after today in UTC.
    pub fn parse(text: &str, now: SystemTime) -> Option<Self> {
        let date = Self::stored(text)?;
        // ISO dates sort as text.
        (date.0.as_str() <= &utc_timestamp(now)[..10]).then_some(date)
    }

    /// The date `text` as it was saved, whatever today is by the
    /// computer's clock: that of a Raspberry Pi may be years behind.
    pub(crate) fn stored(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let shaped = bytes.len() == 10
            && bytes.iter().enumerate().all(|(index, byte)| match index {
                4 | 7 => *byte == b'-',
                _ => byte.is_ascii_digit(),
            });
        if !shaped {
            return None;
        }
        let number = |range: std::ops::Range<usize>| text[range].parse::<i32>().ok();
        let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return None,
        };
        (year >= MIN_BIRTH_YEAR && (1..=days).contains(&day)).then(|| BirthDate(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn year(&self) -> i32 {
        self.0[..4].parse().expect("four digits")
    }
}

/// Only the year, so that no log of a driver ever holds the date.
impl fmt::Debug for BirthDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BirthDate({}-…)", self.year())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// 2026-12-23, at noon in UTC.
    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_027_200)
    }

    fn parse(text: &str) -> Option<String> {
        BirthDate::parse(text, now()).map(|date| date.as_str().to_owned())
    }

    #[test]
    fn real_dates_from_1900_until_today_are_taken() {
        assert_eq!(&utc_timestamp(now())[..10], "2026-12-23");
        for date in [
            "1900-01-01",
            "1987-05-03",
            "2000-02-29",
            "2024-02-29",
            "2026-12-23",
        ] {
            assert_eq!(parse(date).as_deref(), Some(date));
        }
        for date in [
            "",
            "1899-12-31",
            "2026-12-24",
            "1900-02-29",
            "2023-02-29",
            "1987-04-31",
            "1987-13-01",
            "1987-00-01",
            "1987-01-00",
            "1987-1-1",
            "03.05.1987",
            " 1987-05-03",
            "1987-05-03T00:00:00Z",
            "19870503",
            "1987-05-0é",
        ] {
            assert_eq!(parse(date), None, "{date}");
        }
    }

    #[test]
    fn a_log_gets_the_year_only() {
        let date = BirthDate::parse("1987-05-03", now()).unwrap();
        assert_eq!(date.year(), 1987);
        assert_eq!(format!("{date:?}"), "BirthDate(1987-…)");
    }
}
