//! Drivers, cars, teams and profiles as messages name them, and who
//! drives on a lane.

use slotpilot_store::{Named, ResultDriver};

use super::*;

/// A driver as race views show them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct DriverRef {
    pub id: i64,
    /// The name on one line: "First Last".
    pub name: String,
    pub first_name: String,
    #[schema(required = true)]
    pub last_name: Option<String>,
    /// Three characters, for narrow views.
    pub short_name: String,
    /// What announcements call the driver; `None`: the first name. They
    /// never say the last name.
    #[schema(required = true)]
    pub spoken_name: Option<String>,
    /// Where the photo is served, with a version so browsers reload a new
    /// one; `None` without a photo.
    #[schema(required = true)]
    pub photo: Option<String>,
    /// Where the winner melody is served, versioned as the photo; `None`
    /// without one.
    #[schema(required = true)]
    pub melody: Option<String>,
    /// The year of birth, only where another driver of the run has the
    /// same name, to tell them apart; missing otherwise. The full date is
    /// for race control alone and in no message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub birth_year: Option<i32>,
    /// The year of birth as the drivers list has it, shown or not: never
    /// in a message, a journal or a result, only to fill `birth_year`.
    #[serde(skip)]
    pub known_year: Option<i32>,
}

impl Named for DriverRef {
    fn driver_id(&self) -> Option<i64> {
        Some(self.id)
    }
    fn name(&self) -> &str {
        &self.name
    }
    /// One read back from a journal knows only the year shown.
    fn known_year(&self) -> Option<i32> {
        self.known_year.or(self.birth_year)
    }
    fn show_year(&mut self, year: Option<i32>) {
        self.known_year = self.known_year();
        self.birth_year = year;
    }
}

/// The driver as a result keeps them, with the year of birth if it shows.
impl From<&DriverRef> for ResultDriver {
    fn from(driver: &DriverRef) -> Self {
        ResultDriver {
            id: driver.id,
            name: driver.name.clone(),
            short_name: driver.short_name.clone(),
            birth_year: driver.birth_year,
        }
    }
}

impl DriverRef {
    /// A driver of whom only the name on one line is known, without a
    /// photo; the name is split as [`DriverName::split`] does.
    pub fn named(id: i64, name: &str, short_name: &str) -> Self {
        let name = DriverName::split(name);
        DriverRef {
            id,
            name: name.full(),
            first_name: name.first,
            last_name: name.last,
            short_name: short_name.to_owned(),
            spoken_name: None,
            photo: None,
            melody: None,
            birth_year: None,
            known_year: None,
        }
    }

    /// The driver of a saved result, as it names them.
    pub fn of_result(driver: &ResultDriver) -> Self {
        DriverRef {
            birth_year: driver.birth_year,
            ..DriverRef::named(driver.id, &driver.name, &driver.short_name)
        }
    }

    /// What announcements call the driver.
    pub fn spoken(&self) -> &str {
        self.spoken_name.as_deref().unwrap_or(&self.first_name)
    }
}

/// A car as race views show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CarRef {
    pub id: i64,
    pub name: String,
    /// The car's own scale as the denominator of 1:n, if it has one.
    #[schema(required = true)]
    pub scale: Option<u32>,
    /// Where the car's image is served, with a version so browsers reload
    /// a new one; `None` without an image.
    #[schema(required = true)]
    pub photo: Option<String>,
}

/// The driver and car assigned to a lane. With a team, `driver` is the
/// one at the controller (in setup, the one who starts).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneEntry {
    pub driver: Option<DriverRef>,
    pub car: Option<CarRef>,
    /// The team on the lane, saved or put together for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamRef>,
    /// Every driver of the team, in the order offered; empty for a single
    /// driver.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drivers: Vec<DriverRef>,
}

/// A team as race views show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TeamRef {
    /// The saved team; `None` for drivers put together for the lane only.
    #[schema(required = true)]
    pub id: Option<i64>,
    pub name: String,
    /// Three characters, for narrow views.
    pub short_name: String,
    /// How announcements say the name; `None`: as written.
    #[schema(required = true)]
    pub spoken_name: Option<String>,
    /// Where a saved team's winner melody is served, versioned as a
    /// driver's photo; `None` without one, and always for drivers put
    /// together for the lane only.
    #[schema(required = true)]
    pub melody: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ProfileRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ProfileLists {
    pub tracks: Vec<ProfileRef>,
    pub races: Vec<ProfileRef>,
}
