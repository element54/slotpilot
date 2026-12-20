//! Drivers and cars: who drives on each lane, and the drivers chosen for
//! a race in heats.

use super::*;

impl App {
    /// Drivers, cars and photos, for the HTTP API.
    pub fn roster(&self) -> &Roster {
        &self.roster
    }

    /// Reads who drives what on each lane, and the drivers chosen for a
    /// race in heats, again and sends it to every browser; after a driver
    /// or car changed.
    pub fn refresh_lanes(&self) {
        match self.roster.lane_entries() {
            Ok(entries) => self.session().set_lane_entries(entries),
            Err(error) => tracing::error!("cannot read the lane assignments: {error}"),
        }
        let wanted = self.session().entrant_ids();
        match self.roster.entrants(&wanted, true) {
            Ok(entrants) => self.session().refresh_entrants(entrants),
            Err(error) => tracing::error!("cannot read the chosen drivers: {error:?}"),
        }
        self.publish();
    }

    /// Chooses the drivers of a race in heats, after checking they exist.
    pub(super) fn set_entrants(&self, wanted: &[EntrantInput]) -> Result<(), ErrorCode> {
        if !self.session().in_setup() {
            return Err(ErrorCode::NotAllowed);
        }
        let entrants = self
            .roster
            .entrants(wanted, false)
            .map_err(|error| match error {
                EntrantError::UnknownDriver => ErrorCode::UnknownDriver,
                EntrantError::UnknownCar => ErrorCode::UnknownCar,
                EntrantError::Db(error) => {
                    tracing::error!("cannot read the chosen drivers: {error}");
                    ErrorCode::NotAllowed
                }
            })?;
        self.change(|session| session.set_entrants(entrants))
    }
}
