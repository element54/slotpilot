//! Drivers of the same name in one run or one table: only there the year
//! of birth shows beside the name, for those of them who have one.

use std::collections::{HashMap, HashSet};

use crate::evening_overview::OverviewCompetitor;
use crate::results::ResultDriver;
use crate::roster_file::name_key;

/// Someone who may share their name with another.
pub trait Named {
    /// Who it is: the same key is the same driver, named twice. `None` for
    /// anyone but a driver, e.g. a team.
    fn driver_id(&self) -> Option<i64>;
    /// The name on one line.
    fn name(&self) -> &str;
    /// The year of birth known, shown or not.
    fn known_year(&self) -> Option<i32>;
    /// Shows the year, or none.
    fn show_year(&mut self, year: Option<i32>);
}

/// Shows the year of birth of every driver of `everyone` who shares their
/// name with another driver there (compared as [`crate::same_name`] does)
/// and has one, and nobody else's. `everyone` are the drivers of one run
/// or table; a driver may be in it several times.
pub fn show_needed_years<'a, T: Named + 'a>(everyone: impl IntoIterator<Item = &'a mut T>) {
    let mut everyone: Vec<&mut T> = everyone.into_iter().collect();
    let mut named: HashMap<String, HashSet<i64>> = HashMap::new();
    for one in &everyone {
        if let Some(id) = one.driver_id() {
            named.entry(name_key(one.name())).or_default().insert(id);
        }
    }
    for one in &mut everyone {
        let shared = one.driver_id().is_some()
            && named
                .get(&name_key(one.name()))
                .is_some_and(|ids| ids.len() > 1);
        let year = one.known_year().filter(|_| shared);
        one.show_year(year);
    }
}

/// `name` with the year of birth behind it, if one shows: "Jonas Keller
/// (1987)".
pub fn with_year(name: &str, birth_year: Option<i32>) -> String {
    match birth_year {
        Some(year) => format!("{name} ({year})"),
        None => name.to_owned(),
    }
}

/// Keeps `newest` in `held`, the driver as the newest result names them,
/// with the year an older one gave if the newest gives none.
pub(crate) fn name_newest(held: &mut Option<ResultDriver>, newest: &ResultDriver) {
    let year = held.as_ref().and_then(|driver| driver.birth_year);
    *held = Some(ResultDriver {
        birth_year: newest.birth_year.or(year),
        ..newest.clone()
    });
}

impl Named for ResultDriver {
    fn driver_id(&self) -> Option<i64> {
        Some(self.id)
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn known_year(&self) -> Option<i32> {
        self.birth_year
    }
    fn show_year(&mut self, year: Option<i32>) {
        self.birth_year = year;
    }
}

impl Named for OverviewCompetitor {
    fn driver_id(&self) -> Option<i64> {
        self.driver
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn known_year(&self) -> Option<i32> {
        self.birth_year
    }
    fn show_year(&mut self, year: Option<i32>) {
        self.birth_year = year;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn driver(id: i64, name: &str, birth_year: Option<i32>) -> ResultDriver {
        ResultDriver {
            id,
            name: name.to_owned(),
            short_name: "DRV".to_owned(),
            birth_year,
        }
    }

    #[test]
    fn only_drivers_of_the_same_name_show_their_year() {
        let mut drivers = [
            driver(1, "Jonas Keller", Some(1987)),
            driver(2, "jonas  KELLER", Some(2001)),
            driver(3, "Jonas Keller", None),
            driver(4, "Anna Berg", Some(1990)),
            driver(4, "Anna Berg", Some(1990)),
        ];
        show_needed_years(&mut drivers);
        let years = drivers.map(|driver| driver.birth_year);
        assert_eq!(years, [Some(1987), Some(2001), None, None, None]);
    }
}
