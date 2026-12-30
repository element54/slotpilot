//! What of two states of something is another one, for whoever has to
//! choose, and what each says that the other leaves open.

use std::collections::HashMap;

use serde::Serialize;

use super::answers::{Difference, PackageField};
use super::document::Named;
use super::in_heats::given;
use super::{
    CarContent, DayContent, DriverContent, PackageEntrant, PlanSection, ResultContent,
    SeriesContent, TeamContent,
};
use crate::identity::content_hash;
use crate::result_penalties::ResultPenaltyStatus;
use crate::results::{RaceResult, ResultDriver};
use crate::uuids::Uuid;

/// What everything of the package and of here is called, by the UUID it
/// has here.
#[derive(Debug, Default)]
pub(super) struct Called(pub HashMap<Uuid, String>);

impl Called {
    fn name(&self, uuid: Uuid) -> String {
        let known = self.0.get(&uuid).cloned();
        known.unwrap_or_else(|| uuid.to_string())
    }

    fn entrant(&self, entrant: &PackageEntrant) -> String {
        let crew = std::iter::once(&entrant.driver).chain(&entrant.co_drivers);
        let crew: Vec<String> = crew.map(|driver| self.name(*driver)).collect();
        let crew = crew.join(", ");
        match entrant.team {
            Some(team) => format!("{}: {crew}", self.name(team)),
            None => crew,
        }
    }

    fn section(&self, section: &PlanSection) -> String {
        let profile = section.race_profile.map(|uuid| self.name(uuid));
        format!("{}: {}", word(&section.kind), profile.unwrap_or_default())
    }
}

/// `value` as the API has it, without quotes.
fn word(value: &impl Serialize) -> String {
    let value = serde_json::to_value(value).unwrap_or_default();
    match value {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    }
}

/// Collects differences: `here` comes first everywhere.
#[derive(Default)]
struct Differences(Vec<Difference>);

impl Differences {
    fn value<T: PartialEq + Serialize>(&mut self, field: PackageField, here: &T, there: &T) {
        self.text(field, Some(word(here)), Some(word(there)));
    }

    fn option<T: Serialize>(&mut self, field: PackageField, here: &Option<T>, there: &Option<T>) {
        self.text(field, here.as_ref().map(word), there.as_ref().map(word));
    }

    fn text(&mut self, field: PackageField, here: Option<String>, there: Option<String>) {
        if here != there {
            self.0.push(Difference {
                field,
                here,
                there,
                only_here: Vec::new(),
                only_there: Vec::new(),
            });
        }
    }

    /// Two lists, whose items `text` names.
    fn list<T: PartialEq>(
        &mut self,
        field: PackageField,
        here: &[T],
        there: &[T],
        text: impl Fn(&T) -> String,
    ) {
        if here == there {
            return;
        }
        self.0.push(Difference {
            field,
            here: None,
            there: None,
            only_here: without(here, there).into_iter().map(&text).collect(),
            only_there: without(there, here).into_iter().map(&text).collect(),
        });
    }

    fn entrants(&mut self, here: &[PackageEntrant], there: &[PackageEntrant], called: &Called) {
        let field = PackageField::Entrants;
        self.list(field, here, there, |entrant| {
            let name = called.entrant(entrant);
            // There on both sides, but with another car.
            let others = here.iter().chain(there).filter(|other| *other != entrant);
            let mut namesakes = others.filter(|other| called.entrant(other) == name);
            match (namesakes.next(), entrant.car) {
                (Some(_), Some(car)) => format!("{name} ({})", called.name(car)),
                _ => name,
            }
        });
    }
}

/// The items of `list` that `other` does not have, one it has fewer of as
/// often as they are missing.
fn without<'a, T: PartialEq>(list: &'a [T], other: &[T]) -> Vec<&'a T> {
    let mut left: Vec<&T> = other.iter().collect();
    let missing = |item: &&T| match left.iter().position(|other| *other == *item) {
        Some(index) => {
            left.swap_remove(index);
            false
        }
        None => true,
    };
    list.iter().filter(missing).collect()
}

/// A content that can be compared for somebody to read, and completed.
pub(super) trait State: Serialize + Clone + PartialEq {
    /// Where `there` is another one than this, the one here.
    fn differences(&self, there: &Self, called: &Called) -> Vec<Difference>;

    /// The hash its versions go by.
    fn hash(&self) -> String {
        content_hash(self)
    }

    /// This with what only `other` says: for two made apart, where nobody
    /// ever took anything away.
    fn completed(&self, _other: &Self) -> Self {
        self.clone()
    }
}

fn or<T: Clone>(own: &Option<T>, other: &Option<T>) -> Option<T> {
    own.clone().or_else(|| other.clone())
}

impl State for DriverContent {
    fn differences(&self, there: &Self, called: &Called) -> Vec<Difference> {
        let mut found = Differences::default();
        found.value(PackageField::FirstName, &self.first_name, &there.first_name);
        found.option(PackageField::LastName, &self.last_name, &there.last_name);
        found.value(PackageField::ShortName, &self.short_name, &there.short_name);
        found.option(
            PackageField::SpokenName,
            &self.spoken_name,
            &there.spoken_name,
        );
        found.option(PackageField::BirthDate, &self.birth_date, &there.birth_date);
        found.value(PackageField::Guest, &self.guest, &there.guest);
        let car = |car: Option<Uuid>| car.map(|car| called.name(car));
        if self.preferred_car != there.preferred_car {
            let (here, there) = (car(self.preferred_car), car(there.preferred_car));
            found.text(PackageField::PreferredCar, here, there);
        }
        found.option(PackageField::Photo, &self.photo, &there.photo);
        found.option(PackageField::Melody, &self.melody, &there.melody);
        found.0
    }

    fn completed(&self, other: &Self) -> Self {
        Self {
            last_name: or(&self.last_name, &other.last_name),
            spoken_name: or(&self.spoken_name, &other.spoken_name),
            birth_date: or(&self.birth_date, &other.birth_date),
            // A guest at one club is a regular driver at theirs.
            guest: self.guest && other.guest,
            preferred_car: or(&self.preferred_car, &other.preferred_car),
            photo: or(&self.photo, &other.photo),
            melody: or(&self.melody, &other.melody),
            ..self.clone()
        }
    }
}

impl State for CarContent {
    fn differences(&self, there: &Self, _: &Called) -> Vec<Difference> {
        let mut found = Differences::default();
        found.value(PackageField::Name, &self.name, &there.name);
        found.option(PackageField::Maker, &self.maker, &there.maker);
        found.option(PackageField::Model, &self.model, &there.model);
        found.option(PackageField::Scale, &self.scale, &there.scale);
        found.option(PackageField::Class, &self.class, &there.class);
        found.option(PackageField::Photo, &self.photo, &there.photo);
        found.0
    }

    fn completed(&self, other: &Self) -> Self {
        Self {
            name: self.name.clone(),
            maker: or(&self.maker, &other.maker),
            model: or(&self.model, &other.model),
            scale: or(&self.scale, &other.scale),
            class: or(&self.class, &other.class),
            photo: or(&self.photo, &other.photo),
        }
    }
}

impl State for TeamContent {
    fn differences(&self, there: &Self, called: &Called) -> Vec<Difference> {
        let mut found = Differences::default();
        found.value(PackageField::Name, &self.name, &there.name);
        found.value(PackageField::ShortName, &self.short_name, &there.short_name);
        found.option(
            PackageField::SpokenName,
            &self.spoken_name,
            &there.spoken_name,
        );
        found.list(PackageField::Members, &self.members, &there.members, |id| {
            called.name(*id)
        });
        found.option(PackageField::Melody, &self.melody, &there.melody);
        found.0
    }

    fn completed(&self, other: &Self) -> Self {
        let members = match self.members.is_empty() {
            true => other.members.clone(),
            false => self.members.clone(),
        };
        Self {
            name: self.name.clone(),
            short_name: self.short_name.clone(),
            spoken_name: or(&self.spoken_name, &other.spoken_name),
            members,
            melody: or(&self.melody, &other.melody),
        }
    }
}

impl State for SeriesContent {
    fn differences(&self, there: &Self, called: &Called) -> Vec<Difference> {
        let mut found = Differences::default();
        found.value(PackageField::Name, &self.name, &there.name);
        found.value(PackageField::Kind, &self.kind, &there.kind);
        let points = |points: &[u32]| {
            let points: Vec<String> = points.iter().map(u32::to_string).collect();
            Some(points.join(", "))
        };
        let (here, theirs) = (&self.scheme, &there.scheme);
        found.text(
            PackageField::Points,
            points(&here.points),
            points(&theirs.points),
        );
        found.value(PackageField::Linear, &here.linear, &theirs.linear);
        found.value(
            PackageField::FastestLap,
            &here.fastest_lap,
            &theirs.fastest_lap,
        );
        found.value(PackageField::Pole, &here.pole, &theirs.pole);
        found.value(
            PackageField::Participation,
            &here.participation,
            &theirs.participation,
        );
        found.value(
            PackageField::DropResults,
            &self.drop_results,
            &there.drop_results,
        );
        found.value(PackageField::TieBreak, &self.tie_break, &there.tie_break);
        found.value(PackageField::Closed, &self.closed, &there.closed);
        found.entrants(&self.entrants, &there.entrants, called);
        found.list(PackageField::Plan, &self.plan, &there.plan, |section| {
            called.section(section)
        });
        found.0
    }
}

impl State for DayContent {
    fn differences(&self, there: &Self, called: &Called) -> Vec<Difference> {
        let mut found = Differences::default();
        found.value(PackageField::Name, &self.name, &there.name);
        found.option(PackageField::Date, &self.date, &there.date);
        let name = |uuid: Option<Uuid>| uuid.map(|uuid| called.name(uuid));
        found.text(PackageField::Track, name(self.track), name(there.track));
        found.value(PackageField::Cancelled, &self.cancelled, &there.cancelled);
        if self.entrants != there.entrants {
            // Without its own it follows the series.
            let of = |day: &Self| day.entrants.clone().unwrap_or_default();
            let before = found.0.len();
            found.entrants(&of(self), &of(there), called);
            if found.0.len() == before {
                found.unnamed(PackageField::Entrants);
            }
        }
        if self.plan != there.plan {
            let of = |day: &Self| day.plan.clone().unwrap_or_default();
            let before = found.0.len();
            found.list(PackageField::Plan, &of(self), &of(there), |section| {
                called.section(section)
            });
            if found.0.len() == before {
                found.unnamed(PackageField::Plan);
            }
        }
        if self.driven != there.driven {
            let began = |day: &Self| day.driven.as_ref().map(|driven| driven.started_at.clone());
            let (here, theirs) = (began(self), began(there));
            found.either(PackageField::Driven, here, theirs);
        }
        if self.race != there.race {
            found.either(PackageField::Race, name(self.race), name(there.race));
        }
        if self.qualifying != there.qualifying {
            let (here, theirs) = (name(self.qualifying), name(there.qualifying));
            found.either(PackageField::Qualifying, here, theirs);
        }
        found.0
    }
}

impl Differences {
    /// Those of `named` with another one in their place by `to`.
    fn renamed(
        &mut self,
        field: PackageField,
        named: &[Option<Uuid>],
        to: &HashMap<Uuid, Uuid>,
        called: &Called,
    ) {
        let changed = named.iter().flatten().filter_map(|uuid| {
            let to = to.get(uuid)?;
            Some((called.name(*uuid), called.name(*to)))
        });
        let (only_here, only_there): (Vec<_>, Vec<_>) = changed.unzip();
        if !only_here.is_empty() {
            self.0.push(Difference {
                field,
                here: None,
                there: None,
                only_here,
                only_there,
            });
        }
    }

    /// A field that is another one without anything to show for it.
    fn unnamed(&mut self, field: PackageField) {
        self.either(field, None, None);
    }

    /// As [`text`](Self::text), where both are known to differ though they
    /// may be called the same.
    fn either(&mut self, field: PackageField, here: Option<String>, there: Option<String>) {
        self.0.push(Difference {
            field,
            here,
            there,
            only_here: Vec::new(),
            only_there: Vec::new(),
        });
    }
}

/// A result with its document, whose numbers are those of the package.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub(super) struct ResultState {
    pub content: ResultContent,
    #[serde(skip)]
    pub document: RaceResult,
}

/// The kind of a penalty or a correction, and whether it was taken back.
fn said(value: &impl Serialize, revoked: bool) -> String {
    let value = serde_json::to_value(value).unwrap_or_default();
    let kind = value["kind"].as_str().unwrap_or_default();
    match revoked {
        true => format!("{kind}, revoked"),
        false => kind.to_owned(),
    }
}

/// `result` without what is compared apart.
fn rest(result: &RaceResult) -> RaceResult {
    let mut rest = result.clone();
    rest.penalties.clear();
    rest.corrections.clear();
    rest
}

/// The places in `result` and who has them.
fn places(result: &RaceResult) -> Vec<(usize, String)> {
    let places = result.entries.iter().map(|entry| {
        let crew = entry.driver.iter().chain(&entry.drivers);
        let team = entry.team.as_ref().map(|team| team.name.clone());
        let name = team.or_else(|| crew.map(ResultDriver::shown_name).next());
        (entry.position, name.unwrap_or_default())
    });
    places.collect()
}

impl State for ResultState {
    fn hash(&self) -> String {
        content_hash(&given(&self.content, &self.document))
    }

    fn differences(&self, there: &Self, _: &Called) -> Vec<Difference> {
        let mut found = Differences::default();
        let (here, theirs) = (&self.content, &there.content);
        found.option(PackageField::Name, &here.name, &theirs.name);
        if here.certificate != theirs.certificate {
            let event = |content: &ResultContent| {
                let texts = content.certificate.as_ref();
                texts.map(|texts| texts.event.clone())
            };
            found.either(PackageField::Certificate, event(here), event(theirs));
        }
        let who = |driver: &Option<ResultDriver>, lane: Option<usize>| match (driver, lane) {
            (Some(driver), _) => driver.shown_name(),
            (None, Some(lane)) => lane.to_string(),
            (None, None) => String::new(),
        };
        let (here, theirs) = (&self.document, &there.document);
        found.list(
            PackageField::Penalties,
            &here.penalties,
            &theirs.penalties,
            |penalty| {
                let who = who(&penalty.driver, penalty.lane);
                let taken_back = penalty.status == ResultPenaltyStatus::Revoked;
                format!("{who}: {}", said(&penalty.penalty, taken_back))
            },
        );
        found.list(
            PackageField::Corrections,
            &here.corrections,
            &theirs.corrections,
            |correction| {
                let who = who(&correction.driver, correction.lane);
                format!(
                    "{who}: {}",
                    said(&correction.correction, correction.revoked)
                )
            },
        );
        found.list(
            PackageField::Standings,
            &places(here),
            &places(theirs),
            |(position, name)| format!("{position}. {name}"),
        );
        if found.0.is_empty() && rest(here) != rest(theirs) {
            found.unnamed(PackageField::Document);
        }
        found.0
    }
}

/// Whom `result` names here that become others by `to`.
pub(super) fn renamed(
    result: &ResultContent,
    to: &HashMap<Uuid, Uuid>,
    called: &Called,
) -> Vec<Difference> {
    let mut found = Differences::default();
    for (field, named) in [
        (PackageField::Drivers, Named::Driver),
        (PackageField::Cars, Named::Car),
        (PackageField::Teams, Named::Team),
    ] {
        found.renamed(field, result.list(named), to, called);
    }
    found.0
}
