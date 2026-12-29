//! Who enters a run, by id: the shape of the one list of drivers, kept for
//! the next run by the service and as JSON with a series (its regular
//! drivers) and a race evening (who drives there).
//!
//! JSON has no foreign keys, so a list may name somebody deleted since.
//! They are left out whenever a list is read, as the service leaves them
//! out of the next run; ids never come back, so none can mean anybody else.

use std::collections::HashSet;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db::{Database, DbError};

/// A driver and their car, by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EntrantInput {
    /// The driver, or the one of a team who starts.
    pub driver: i64,
    pub car: Option<i64>,
    /// A saved team entering, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<i64>,
    /// The other drivers of a team.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub co_drivers: Vec<i64>,
}

impl EntrantInput {
    /// Every driver of the entrant, the one who starts first.
    pub fn drivers(&self) -> impl Iterator<Item = i64> + '_ {
        std::iter::once(self.driver).chain(self.co_drivers.iter().copied())
    }
}

fn exists(conn: &Connection, sql: &str, id: i64) -> Result<bool, DbError> {
    Ok(conn.prepare_cached(sql)?.exists([id])?)
}

const DRIVER: &str = "SELECT 1 FROM drivers WHERE id = ?1";
const CAR: &str = "SELECT 1 FROM cars WHERE id = ?1";
const TEAM: &str = "SELECT 1 FROM teams WHERE id = ?1";

impl Database {
    /// `entrants` without the drivers, cars and teams deleted since: a team
    /// whose starter is gone starts with the next, one without a driver
    /// left is no entrant any more.
    pub(crate) fn entrants_left(
        &self,
        entrants: Vec<EntrantInput>,
    ) -> Result<Vec<EntrantInput>, DbError> {
        let there = |sql: &str, id: Option<i64>| -> Result<Option<i64>, DbError> {
            match id {
                Some(id) if exists(self.conn(), sql, id)? => Ok(Some(id)),
                _ => Ok(None),
            }
        };
        let mut left = Vec::with_capacity(entrants.len());
        for entrant in entrants {
            let mut crew = Vec::new();
            for driver in entrant.drivers() {
                crew.extend(there(DRIVER, Some(driver))?);
            }
            if crew.is_empty() {
                continue;
            }
            left.push(EntrantInput {
                driver: crew.remove(0),
                car: there(CAR, entrant.car)?,
                team: there(TEAM, entrant.team)?,
                co_drivers: crew,
            });
        }
        Ok(left)
    }

    /// Whether `entrants` may be kept: everybody and everything is there,
    /// and no driver or team enters twice.
    pub(crate) fn entrants_are_valid(&self, entrants: &[EntrantInput]) -> Result<bool, DbError> {
        let mut drivers = HashSet::new();
        let mut teams = HashSet::new();
        for entrant in entrants {
            for driver in entrant.drivers() {
                if !drivers.insert(driver) || !exists(self.conn(), DRIVER, driver)? {
                    return Ok(false);
                }
            }
            if let Some(team) = entrant.team
                && (!teams.insert(team) || !exists(self.conn(), TEAM, team)?)
            {
                return Ok(false);
            }
            if let Some(car) = entrant.car
                && !exists(self.conn(), CAR, car)?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
