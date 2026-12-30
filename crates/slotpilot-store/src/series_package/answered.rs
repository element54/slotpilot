//! What changes in everything that names somebody once a package's driver,
//! car or team is said to be another one here than before.
//!
//! Up to now both were taken for one, so what came from elsewhere names the
//! one here where it is about the other. It follows the answer, whatever its
//! versions say. What was driven here is about the one here, though the
//! package has both as one: it keeps them, and so do the lists of whom it
//! goes with.

use std::collections::{HashMap, HashSet};

use super::document::Named;
use super::{
    CarContent, DayContent, DriverContent, PackageEntrant, ResultContent, SeriesContent,
    TeamContent,
};
use crate::uuids::Uuid;

/// One of the package that was, or still is by a UUID, somebody else here.
#[derive(Debug)]
pub(super) struct Answered {
    /// Every UUID of the package's.
    pub there: Vec<Uuid>,
    /// Who it is here, by the UUID of its own.
    pub is: Uuid,
    /// Whom else its UUIDs name here, or did.
    pub before: Vec<Uuid>,
    /// The choices of this package say so, no UUID known before.
    pub now: bool,
}

/// Somebody here who is meant by what the package calls otherwise.
#[derive(Debug, Clone, Copy)]
pub(super) struct Meant<'a> {
    pub of: &'a Answered,
    pub who: Uuid,
}

/// Of `answered` those `there` names, in the UUIDs of the package, where
/// `here` still names somebody they were before. `is` says who a UUID of the
/// package is here.
pub(super) fn meant<'a>(
    answered: &'a [Answered],
    here: &[Uuid],
    there: &[Uuid],
    is: impl Fn(Uuid) -> Uuid,
) -> Vec<Meant<'a>> {
    let mut meant = Vec::new();
    for of in answered {
        let named = |one: &Answered| one.there.iter().any(|uuid| there.contains(uuid));
        if !named(of) || here.contains(&of.is) {
            continue;
        }
        // The package names that one too.
        let itself = |who: &Uuid| there.iter().any(|uuid| is(*uuid) == *who);
        let mut before = of.before.iter();
        if let Some(who) = before.find(|who| here.contains(who) && !itself(who)) {
            meant.push(Meant { of, who: *who });
        }
    }
    meant
}

/// A result driven here.
#[derive(Debug)]
pub(super) struct DrivenHere {
    pub run: String,
    pub result: Option<Uuid>,
    /// The drivers, cars and teams it names.
    pub names: HashSet<Uuid>,
}

/// What names drivers, cars or teams, by the UUIDs they have here.
pub(super) trait Names {
    fn named(&self) -> Vec<Uuid>;
    /// This with others in the place of those `to` has.
    fn renamed(&self, to: &HashMap<Uuid, Uuid>) -> Self;
}

fn one(uuid: Uuid, to: &HashMap<Uuid, Uuid>) -> Uuid {
    to.get(&uuid).copied().unwrap_or(uuid)
}

fn all(uuids: &[Uuid], to: &HashMap<Uuid, Uuid>) -> Vec<Uuid> {
    uuids.iter().map(|uuid| one(*uuid, to)).collect()
}

impl Names for Vec<PackageEntrant> {
    fn named(&self) -> Vec<Uuid> {
        let named = self.iter().flat_map(|entrant| {
            let crew = std::iter::once(entrant.driver).chain(entrant.co_drivers.iter().copied());
            crew.chain(entrant.car).chain(entrant.team)
        });
        named.collect()
    }

    fn renamed(&self, to: &HashMap<Uuid, Uuid>) -> Self {
        let renamed = self.iter().map(|entrant| PackageEntrant {
            driver: one(entrant.driver, to),
            co_drivers: all(&entrant.co_drivers, to),
            car: entrant.car.map(|car| one(car, to)),
            team: entrant.team.map(|team| one(team, to)),
        });
        renamed.collect()
    }
}

impl Names for SeriesContent {
    fn named(&self) -> Vec<Uuid> {
        self.entrants.named()
    }

    fn renamed(&self, to: &HashMap<Uuid, Uuid>) -> Self {
        SeriesContent {
            entrants: self.entrants.renamed(to),
            ..self.clone()
        }
    }
}

impl Names for DayContent {
    fn named(&self) -> Vec<Uuid> {
        self.entrants.iter().flat_map(Names::named).collect()
    }

    fn renamed(&self, to: &HashMap<Uuid, Uuid>) -> Self {
        let entrants = self.entrants.as_ref();
        DayContent {
            entrants: entrants.map(|entrants| entrants.renamed(to)),
            ..self.clone()
        }
    }
}

impl Names for TeamContent {
    fn named(&self) -> Vec<Uuid> {
        self.members.clone()
    }

    fn renamed(&self, to: &HashMap<Uuid, Uuid>) -> Self {
        TeamContent {
            members: all(&self.members, to),
            ..self.clone()
        }
    }
}

impl Names for DriverContent {
    fn named(&self) -> Vec<Uuid> {
        self.preferred_car.into_iter().collect()
    }

    fn renamed(&self, to: &HashMap<Uuid, Uuid>) -> Self {
        DriverContent {
            preferred_car: self.preferred_car.map(|car| one(car, to)),
            ..self.clone()
        }
    }
}

impl Names for CarContent {
    fn named(&self) -> Vec<Uuid> {
        Vec::new()
    }

    fn renamed(&self, _: &HashMap<Uuid, Uuid>) -> Self {
        self.clone()
    }
}

impl ResultContent {
    /// Whom of a kind it names, by their numbers in the document.
    pub(super) fn list(&self, named: Named) -> &[Option<Uuid>] {
        match named {
            Named::Driver => &self.drivers,
            Named::Car => &self.cars,
            Named::Team => &self.teams,
        }
    }
}

impl Names for ResultContent {
    fn named(&self) -> Vec<Uuid> {
        let lists = [&self.drivers, &self.cars, &self.teams];
        lists.into_iter().flatten().flatten().copied().collect()
    }

    fn renamed(&self, to: &HashMap<Uuid, Uuid>) -> Self {
        let list = |list: &[Option<Uuid>]| {
            let renamed = list.iter().map(|uuid| uuid.map(|uuid| one(uuid, to)));
            renamed.collect()
        };
        ResultContent {
            drivers: list(&self.drivers),
            cars: list(&self.cars),
            teams: list(&self.teams),
            ..self.clone()
        }
    }
}
