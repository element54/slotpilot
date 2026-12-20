//! Drivers, cars, teams and profiles as messages name them, and who
//! drives on a lane.

use super::*;

/// A driver as race views show them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(from = "JournaledDriver")]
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
        }
    }

    /// What announcements call the driver.
    pub fn spoken(&self) -> &str {
        self.spoken_name.as_deref().unwrap_or(&self.first_name)
    }
}

/// A driver as the journal holds them. Journals of earlier versions have
/// only `name`, which is split.
#[derive(Deserialize)]
struct JournaledDriver {
    id: i64,
    name: String,
    #[serde(default)]
    first_name: Option<String>,
    #[serde(default)]
    last_name: Option<String>,
    short_name: String,
    spoken_name: Option<String>,
    photo: Option<String>,
    #[serde(default)]
    melody: Option<String>,
}

impl From<JournaledDriver> for DriverRef {
    fn from(driver: JournaledDriver) -> Self {
        let name = match &driver.first_name {
            Some(first) => DriverName::new(first, driver.last_name.as_deref()),
            None => DriverName::split(&driver.name),
        };
        DriverRef {
            id: driver.id,
            name: name.full(),
            first_name: name.first,
            last_name: name.last,
            short_name: driver.short_name,
            spoken_name: driver.spoken_name,
            photo: driver.photo,
            melody: driver.melody,
        }
    }
}

/// A car as race views show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CarRef {
    pub id: i64,
    pub name: String,
    /// The car's own scale as the denominator of 1:n, if it has one.
    #[serde(default)]
    #[schema(required = true)]
    pub scale: Option<u32>,
    /// Where the car's image is served, with a version so browsers reload
    /// a new one; `None` without an image.
    #[serde(default)]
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
    #[serde(default)]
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
