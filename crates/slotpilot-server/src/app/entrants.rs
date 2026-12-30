//! The field: who drives, with their cars and lanes, for every kind of run.

use std::collections::BTreeMap;

use super::*;
use crate::protocol::{CarRef, EntrantDto};

impl App {
    /// Drivers, cars and photos, for the HTTP API.
    pub fn roster(&self) -> &Roster {
        &self.roster
    }

    /// Reads the drivers, teams and cars of the field and on the lanes
    /// again and sends it to every browser; after one of them changed. A
    /// driver deleted leaves the field.
    pub fn refresh_field(&self) {
        let ids = |session: &Session| (session.entrant_ids(), session.lane_car_ids());
        let mut held = ids(&self.session());
        loop {
            let (wanted, cars) = &held;
            let read = self
                .roster
                .entrants(wanted, true)
                .and_then(|entrants| Ok((entrants, self.lane_cars(cars)?)));
            let (entrants, cars) = match read {
                Ok(read) => read,
                Err(error) => {
                    tracing::error!("cannot read the chosen drivers: {error:?}");
                    break;
                }
            };
            let mut session = self.session();
            let now = ids(&session);
            if now == held {
                session.refresh_field(entrants, cars);
                break;
            }
            // Race control changed the field while it was read.
            held = now;
        }
        self.publish();
    }

    /// The cars of `ids`, by lane, that are still there.
    pub(super) fn lane_cars(
        &self,
        ids: &BTreeMap<usize, i64>,
    ) -> Result<Vec<Option<CarRef>>, EntrantError> {
        let lanes = ids.keys().max().map_or(0, |last| last + 1);
        (0..lanes)
            .map(|lane| match ids.get(&lane) {
                Some(&id) => self.roster.car(id),
                None => Ok(None),
            })
            .collect()
    }

    /// The drivers, teams and cars of `wanted`, after checking they exist;
    /// only in setup and while a practice is driven, where the field may
    /// change.
    pub(super) fn wanted_entrants(
        &self,
        wanted: &[EntrantInput],
    ) -> Result<Vec<EntrantDto>, ErrorCode> {
        if !self.session().field_open() {
            return Err(ErrorCode::NotAllowed);
        }
        self.roster.entrants(wanted, false).map_err(entrant_error)
    }

    /// Puts `entrant` on `lane`, or only `car` for nobody, as `sender` said.
    pub(super) fn assign_lane(
        &self,
        lane: usize,
        entrant: Option<EntrantInput>,
        car: Option<i64>,
        sender: &Sender,
    ) -> Result<(), ErrorCode> {
        if !self.session().field_open() {
            return Err(ErrorCode::NotAllowed);
        }
        let entrant = match entrant {
            Some(input) => self.wanted_entrants(&[input])?.pop(),
            None => None,
        };
        let car = match car {
            Some(id) => Some(
                self.roster
                    .car(id)
                    .map_err(entrant_error)?
                    .ok_or(ErrorCode::UnknownCar)?,
            ),
            None => None,
        };
        self.change_field(sender, |session| session.assign_lane(lane, entrant, car))
    }

    /// Applies `change` to who drives, as `sender` said.
    pub(super) fn change_field(
        &self,
        sender: &Sender,
        change: impl FnOnce(&mut Session) -> Result<(), SessionError>,
    ) -> Result<(), ErrorCode> {
        self.change(|session| session.field_given_by(sender.giver.clone(), change))
    }
}

fn entrant_error(error: EntrantError) -> ErrorCode {
    match error {
        EntrantError::UnknownDriver => ErrorCode::UnknownDriver,
        EntrantError::UnknownCar => ErrorCode::UnknownCar,
        EntrantError::UnknownTeam => ErrorCode::UnknownTeam,
        EntrantError::Db(error) => {
            tracing::error!("cannot read the chosen drivers: {error}");
            ErrorCode::NotAllowed
        }
    }
}
