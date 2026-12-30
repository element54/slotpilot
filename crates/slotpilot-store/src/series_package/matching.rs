//! Who of a package is whom here: its drivers, cars and teams.
//!
//! Somebody known here by a UUID is that one. Everybody else may be here
//! all the same, made by hand before the two installations met: one of the
//! same name is suggested, and where nobody can tell a choice has to.
//!
//! Whoever was matched wrongly and disconnected again is not found by a UUID
//! as long as one dropped then comes along: other installations still have
//! both as one, and may say so by the UUID of the one here.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use super::answers::{Candidate, PackageChoices, Traits, UnknownItem};
use super::read::ReadPackage;
use super::{Item, SeriesPackage};
use crate::cars::CarId;
use crate::db::{Database, DbError};
use crate::drivers::DriverId;
use crate::identity;
use crate::roster_file::name_key;
use crate::teams::TeamId;
use crate::uuids::Uuid;

/// Why choices do not go together, and for what of the package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceError {
    pub fault: ChoiceFault,
    pub uuid: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceFault {
    /// Who it is here has to be chosen.
    Open,
    /// The package has nothing of the kind to choose for, or it is known
    /// here as another one.
    UnknownItem,
    /// What it is to be is not here.
    UnknownTarget,
    /// Something else of the package is the same one here.
    SameTarget,
}

impl ChoiceFault {
    /// For programs.
    pub fn as_str(self) -> &'static str {
        match self {
            ChoiceFault::Open => "open",
            ChoiceFault::UnknownItem => "unknown_item",
            ChoiceFault::UnknownTarget => "unknown_target",
            ChoiceFault::SameTarget => "same_target",
        }
    }
}

impl fmt::Display for ChoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.fault {
            ChoiceFault::Open => "who or what it is here has to be chosen",
            ChoiceFault::UnknownItem => "there is nothing to choose for it",
            ChoiceFault::UnknownTarget => "what was chosen for it is not here",
            ChoiceFault::SameTarget => "two of the package cannot be the same one here",
        };
        write!(f, "{}: {what}", self.uuid)
    }
}

/// Somebody or something of the package.
struct There {
    uuid: Uuid,
    further: Vec<Uuid>,
    name: String,
    traits: Traits,
}

impl There {
    /// Every UUID of it, its own one first.
    fn uuids(&self) -> impl Iterator<Item = Uuid> {
        std::iter::once(self.uuid).chain(self.further.iter().copied())
    }
}

/// Somebody or something here.
struct Known {
    id: i64,
    name: String,
    traits: Traits,
}

/// Who one of the package is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Match {
    /// Known here by a UUID.
    Known(i64),
    /// Not known: perhaps the one suggested, else a new one.
    Unknown {
        suggested: Option<i64>,
        /// Nobody can tell.
        open: bool,
        /// Whom it may be, and whether a UUID says so.
        candidates: Vec<(i64, bool)>,
    },
}

/// The one here with a UUID, and whether it is its own.
type ByUuid = HashMap<Uuid, (i64, bool)>;

/// Those here that had a UUID until they were disconnected.
type Dropped = HashMap<Uuid, Vec<i64>>;

/// Whether what is known of both says that they are not the same.
fn contradict(a: &Traits, b: &Traits) -> bool {
    fn differ<T>(a: &Option<T>, b: &Option<T>, same: impl Fn(&T, &T) -> bool) -> bool {
        matches!((a, b), (Some(a), Some(b)) if !same(a, b))
    }
    let same = |a: &String, b: &String| name_key(a) == name_key(b);
    differ(&a.birth_date, &b.birth_date, |a, b| a == b)
        || differ(&a.maker, &b.maker, same)
        || differ(&a.model, &b.model, same)
        || differ(&a.scale, &b.scale, |a, b| a == b)
}

/// Whether both say the same, and anything, of what tells namesakes apart.
fn agree(a: &Traits, b: &Traits) -> bool {
    let key = |text: &Option<String>| text.as_deref().map(name_key);
    let of = |t: &Traits| (t.birth_date.clone(), key(&t.maker), key(&t.model), t.scale);
    of(a) == of(b) && of(a) != (None, None, None, None)
}

/// Who each of `there` is among `here`.
fn matches(there: &[There], here: &[Known], by_uuid: &ByUuid, dropped: &Dropped) -> Vec<Match> {
    // Who may be it, but was said not to be.
    let mut doubted: Vec<Vec<i64>> = Vec::with_capacity(there.len());
    // By UUID: its own decides, else the further ones if they agree.
    let mut found: Vec<Vec<i64>> = Vec::with_capacity(there.len());
    for item in there {
        let mut doubts: Vec<i64> = Vec::new();
        for id in item.uuids().filter_map(|uuid| dropped.get(&uuid)).flatten() {
            if !doubts.contains(id) {
                doubts.push(*id);
            }
        }
        let of = |uuid: &Uuid| {
            let (id, _) = by_uuid.get(uuid)?;
            (!doubts.contains(id)).then_some(*id)
        };
        let mut ids = Vec::new();
        if let Some(id) = of(&item.uuid) {
            ids.push(id);
        } else {
            for id in item.further.iter().filter_map(of) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        found.push(ids);
        doubted.push(doubts);
    }
    // Several of the package that are one here: the one it was made from is
    // it, if there is one.
    let mut wanted: HashMap<i64, usize> = HashMap::new();
    for ids in &found {
        if let [id] = ids.as_slice() {
            *wanted.entry(*id).or_default() += 1;
        }
    }
    let is_it =
        |item: &There, id: i64| wanted[&id] == 1 || by_uuid.get(&item.uuid) == Some(&(id, true));
    let mut known = vec![None; there.len()];
    for (index, item) in there.iter().enumerate() {
        if let [id] = found[index].as_slice()
            && is_it(item, *id)
        {
            known[index] = Some(*id);
        }
    }
    let taken: HashSet<i64> = known.iter().flatten().copied().collect();

    // By name, among whoever is left.
    let mut names: HashMap<String, Vec<&Known>> = HashMap::new();
    for one in here.iter().filter(|one| !taken.contains(&one.id)) {
        names.entry(name_key(&one.name)).or_default().push(one);
    }
    let mut fitting: Vec<Vec<i64>> = vec![Vec::new(); there.len()];
    let mut fits: HashMap<i64, usize> = HashMap::new();
    for (index, item) in there.iter().enumerate() {
        if known[index].is_some() {
            continue;
        }
        let of_name = names.get(&name_key(&item.name));
        let mut left: Vec<&Known> = of_name
            .into_iter()
            .flatten()
            .copied()
            .filter(|one| !contradict(&one.traits, &item.traits))
            .collect();
        if left.iter().any(|one| agree(&one.traits, &item.traits)) {
            left.retain(|one| agree(&one.traits, &item.traits));
        }
        for one in &left {
            *fits.entry(one.id).or_default() += 1;
        }
        fitting[index] = left.iter().map(|one| one.id).collect();
    }

    let mut matches = Vec::with_capacity(there.len());
    for (index, item) in there.iter().enumerate() {
        if let Some(id) = known[index] {
            matches.push(Match::Known(id));
            continue;
        }
        let left = |id: &&i64| !taken.contains(id);
        // One that another of the package is for sure is in doubt no more.
        let doubts = doubted[index].iter().filter(left).count() > 0;
        let by_uuid = found[index].iter().chain(&doubted[index]).filter(left);
        let mut candidates: Vec<(i64, bool)> = by_uuid.map(|id| (*id, true)).collect();
        for one in names.get(&name_key(&item.name)).into_iter().flatten() {
            if !candidates.iter().any(|(id, _)| *id == one.id) {
                candidates.push((one.id, false));
            }
        }
        let suggested = match fitting[index].as_slice() {
            [id] if found[index].is_empty() && !doubts && fits[id] == 1 => Some(*id),
            _ => None,
        };
        let open =
            !found[index].is_empty() || doubts || suggested.is_none() && !fitting[index].is_empty();
        matches.push(Match::Unknown {
            suggested,
            open,
            candidates,
        });
    }
    matches
}

/// Who somebody of the package is, once chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Who {
    /// `None`: a new one.
    pub id: Option<i64>,
    /// Somebody said so, not a UUID known before.
    pub chosen: bool,
    /// The UUID of its own that a new one gets: that of the package, unless
    /// somebody else here has it.
    pub own: Uuid,
}

/// Who each of `there` is by `matches` and `choices`.
fn chosen(
    there: &[There],
    here: &[Known],
    matches: &[Match],
    by_uuid: &ByUuid,
    choices: &BTreeMap<Uuid, Option<i64>>,
) -> Result<Vec<Who>, ChoiceError> {
    let fail = |fault, uuid| Err(ChoiceError { fault, uuid });
    let ids: HashSet<i64> = here.iter().map(|one| one.id).collect();
    let mut seen = 0;
    let mut who = Vec::with_capacity(there.len());
    for (item, is) in there.iter().zip(matches) {
        let choice = choices.get(&item.uuid);
        seen += usize::from(choice.is_some());
        let id = match (is, choice) {
            (Match::Known(id), Some(chosen)) if *chosen != Some(*id) => {
                return fail(ChoiceFault::UnknownItem, item.uuid);
            }
            (Match::Known(id), _) => Some(*id),
            (_, Some(Some(id))) if !ids.contains(id) => {
                return fail(ChoiceFault::UnknownTarget, item.uuid);
            }
            (_, Some(chosen)) => *chosen,
            (Match::Unknown { open: true, .. }, None) => {
                return fail(ChoiceFault::Open, item.uuid);
            }
            (Match::Unknown { suggested, .. }, None) => *suggested,
        };
        let chosen = !matches!(is, Match::Known(_));
        let free = |uuid: &Uuid| !matches!(by_uuid.get(uuid), Some((_, true)));
        let own = match item.uuids().find(free) {
            Some(uuid) => uuid,
            None if id.is_some() => item.uuid,
            // Each is the own one of somebody here: it cannot be new.
            None => return fail(ChoiceFault::UnknownItem, item.uuid),
        };
        who.push(Who { id, chosen, own });
    }
    if seen < choices.len() {
        let known: HashSet<Uuid> = there.iter().map(|item| item.uuid).collect();
        if let Some(uuid) = choices.keys().find(|uuid| !known.contains(uuid)) {
            return fail(ChoiceFault::UnknownItem, *uuid);
        }
    }
    // Whoever is known comes first: what was chosen is at fault.
    let mut all: Vec<_> = there.iter().zip(&who).collect();
    all.sort_by_key(|(_, who)| who.chosen);
    let mut taken = HashSet::new();
    for (item, who) in all {
        if let Some(id) = who.id
            && !taken.insert(id)
        {
            return fail(ChoiceFault::SameTarget, item.uuid);
        }
    }
    Ok(who)
}

/// Of each driver, car and team of a package who it is here, in the order
/// the package has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Matched {
    pub drivers: Vec<Who>,
    pub cars: Vec<Who>,
    pub teams: Vec<Who>,
}

/// Those of one kind of a package, and those here.
struct Kind {
    there: Vec<There>,
    here: Vec<Known>,
    by_uuid: ByUuid,
    dropped: Dropped,
    deleted: HashSet<Uuid>,
}

impl Kind {
    fn new<I: identity::Item>(
        db: &Database,
        there: Vec<There>,
        here: Vec<Known>,
    ) -> Result<Self, DbError> {
        let mut by_uuid = ByUuid::new();
        let mut dropped = Dropped::new();
        let mut deleted = HashSet::new();
        for item in &there {
            for uuid in item.uuids() {
                let had = db.dropped_from::<I>(uuid, true)?;
                if !had.is_empty() {
                    dropped.insert(uuid, had.iter().map(|id| id.number()).collect());
                }
                if let Some(id) = db.item_of_uuid::<I>(uuid)? {
                    let own = db.uuid(id)? == Some(uuid);
                    by_uuid.insert(uuid, (id.number(), own));
                }
            }
            if db.deleted_here(I::KIND, item.uuid)?.is_some() {
                deleted.insert(item.uuid);
            }
        }
        Ok(Self {
            there,
            here,
            by_uuid,
            dropped,
            deleted,
        })
    }

    fn matches(&self) -> Vec<Match> {
        matches(&self.there, &self.here, &self.by_uuid, &self.dropped)
    }

    fn unknown(self) -> Vec<UnknownItem> {
        let matches = self.matches();
        let here: HashMap<i64, &Known> = self.here.iter().map(|one| (one.id, one)).collect();
        let mut unknown = Vec::new();
        for (item, is) in self.there.into_iter().zip(matches) {
            let Match::Unknown {
                suggested,
                open,
                candidates,
            } = is
            else {
                continue;
            };
            // Deleted here: the preview says so, there is nobody to choose.
            if candidates.is_empty() && self.deleted.contains(&item.uuid) {
                continue;
            }
            let candidates = candidates.into_iter().filter_map(|(id, known)| {
                let one = here.get(&id)?;
                Some(Candidate {
                    id,
                    name: one.name.clone(),
                    traits: one.traits.clone(),
                    known,
                })
            });
            unknown.push(UnknownItem {
                uuid: item.uuid,
                name: item.name,
                traits: item.traits,
                suggested,
                open,
                candidates: candidates.collect(),
            });
        }
        unknown
    }

    fn chosen(&self, choices: &BTreeMap<Uuid, Option<i64>>) -> Result<Vec<Who>, ChoiceError> {
        chosen(
            &self.there,
            &self.here,
            &self.matches(),
            &self.by_uuid,
            choices,
        )
    }
}

fn there<T>(items: &[Item<T>], read: impl Fn(&T) -> (String, Traits)) -> Vec<There> {
    let items = items.iter().map(|item| {
        let (name, traits) = read(&item.content);
        There {
            uuid: item.uuid,
            further: item.further_uuids.clone(),
            name,
            traits,
        }
    });
    items.collect()
}

fn drivers(db: &Database, package: &SeriesPackage) -> Result<Kind, DbError> {
    let there = there(&package.drivers, |driver| {
        let traits = Traits {
            short_name: Some(driver.short_name.clone()),
            birth_date: driver.birth_date.clone(),
            photo: driver.photo.clone(),
            ..Traits::default()
        };
        (driver.name(), traits)
    });
    let here = db.drivers()?.into_iter().map(|driver| Known {
        id: driver.id.0,
        name: driver.name.full(),
        traits: Traits {
            short_name: Some(driver.short_name),
            birth_date: driver.birth_date.map(|date| date.as_str().to_owned()),
            ..Traits::default()
        },
    });
    Kind::new::<DriverId>(db, there, here.collect())
}

fn cars(db: &Database, package: &SeriesPackage) -> Result<Kind, DbError> {
    let there = there(&package.cars, |car| {
        let traits = Traits {
            maker: car.maker.clone(),
            model: car.model.clone(),
            scale: car.scale,
            photo: car.photo.clone(),
            ..Traits::default()
        };
        (car.name.clone(), traits)
    });
    let here = db.cars()?.into_iter().map(|car| Known {
        id: car.id.0,
        name: car.name,
        traits: Traits {
            maker: car.maker,
            model: car.model,
            scale: car.scale,
            ..Traits::default()
        },
    });
    Kind::new::<CarId>(db, there, here.collect())
}

fn teams(db: &Database, package: &SeriesPackage) -> Result<Kind, DbError> {
    let names: HashMap<Uuid, String> = (package.drivers.iter())
        .map(|driver| (driver.uuid, driver.content.name()))
        .collect();
    let there = there(&package.teams, |team| {
        let members = team.members.iter().filter_map(|uuid| names.get(uuid));
        let traits = Traits {
            short_name: Some(team.short_name.clone()),
            members: members.cloned().collect(),
            ..Traits::default()
        };
        (team.name.clone(), traits)
    });
    let names: HashMap<DriverId, String> = (db.drivers()?.into_iter())
        .map(|driver| (driver.id, driver.name.full()))
        .collect();
    let here = db.teams()?.into_iter().map(|team| {
        let members = team.members.iter().filter_map(|id| names.get(id));
        Known {
            id: team.id.0,
            name: team.name,
            traits: Traits {
                short_name: Some(team.short_name),
                members: members.cloned().collect(),
                ..Traits::default()
            },
        }
    });
    Kind::new::<TeamId>(db, there, here.collect())
}

/// Those of a package that are not known here by a UUID.
pub(super) struct Unknown {
    pub drivers: Vec<UnknownItem>,
    pub cars: Vec<UnknownItem>,
    pub teams: Vec<UnknownItem>,
}

impl Unknown {
    pub fn of(db: &Database, read: &ReadPackage) -> Result<Self, DbError> {
        Ok(Self {
            drivers: drivers(db, &read.package)?.unknown(),
            cars: cars(db, &read.package)?.unknown(),
            teams: teams(db, &read.package)?.unknown(),
        })
    }
}

impl Matched {
    /// Who everybody of `package` is with `choices`.
    pub fn of(
        db: &Database,
        package: &SeriesPackage,
        choices: &PackageChoices,
    ) -> Result<Result<Self, ChoiceError>, DbError> {
        let drivers = drivers(db, package)?.chosen(&choices.drivers);
        let cars = cars(db, package)?.chosen(&choices.cars);
        let teams = teams(db, package)?.chosen(&choices.teams);
        let all = || {
            Ok(Self {
                drivers: drivers?,
                cars: cars?,
                teams: teams?,
            })
        };
        Ok(all())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uuids::new_uuid;

    fn there(name: &str, born: Option<&str>) -> There {
        There {
            uuid: new_uuid(),
            further: Vec::new(),
            name: name.to_owned(),
            traits: Traits {
                birth_date: born.map(str::to_owned),
                ..Traits::default()
            },
        }
    }

    fn here(id: i64, name: &str, born: Option<&str>) -> Known {
        let There { name, traits, .. } = there(name, born);
        Known { id, name, traits }
    }

    fn unknown(suggested: Option<i64>, open: bool, candidates: &[i64]) -> Match {
        Match::Unknown {
            suggested,
            open,
            candidates: candidates.iter().map(|id| (*id, false)).collect(),
        }
    }

    #[test]
    fn a_namesake_is_suggested_unless_the_birth_date_speaks_against_it() {
        let package = [
            there("Anna  Berg", Some("1990-05-17")),
            there("Ben", Some("1990-05-17")),
            there("Carl", None),
        ];
        let known = [
            here(1, "anna berg", None),
            here(2, "Ben", Some("1991-01-01")),
        ];
        assert_eq!(
            matches(&package, &known, &ByUuid::new(), &Dropped::new()),
            [
                unknown(Some(1), false, &[1]),
                // Still among those to choose from.
                unknown(None, false, &[2]),
                unknown(None, false, &[]),
            ]
        );
    }

    #[test]
    fn of_several_namesakes_the_birth_date_tells_or_somebody_has_to() {
        let known = [
            here(1, "Anna", Some("1990-05-17")),
            here(2, "Anna", None),
            here(3, "Anna", Some("1970-01-01")),
        ];
        let of = |born| {
            matches(
                &[there("Anna", born)],
                &known,
                &ByUuid::new(),
                &Dropped::new(),
            )
        };
        assert_eq!(
            of(Some("1990-05-17")),
            [unknown(Some(1), false, &[1, 2, 3])]
        );
        assert_eq!(of(None), [unknown(None, true, &[1, 2, 3])]);
        // Two of the package may both be the one here.
        let twice = [there("Ben", None), there("Ben", None)];
        let of = matches(
            &twice,
            &[here(7, "Ben", None)],
            &ByUuid::new(),
            &Dropped::new(),
        );
        assert_eq!(of, [unknown(None, true, &[7]), unknown(None, true, &[7])]);
    }

    #[test]
    fn a_uuid_decides_before_any_name() {
        let mut anna = there("Anna", None);
        let foreign = new_uuid();
        anna.further = vec![foreign];
        let namesake = there("Anna", None);
        let known = [here(1, "Annika", None), here(2, "Anna", None)];
        let by_uuid = ByUuid::from([(foreign, (1, false))]);
        assert_eq!(
            matches(&[anna, namesake], &known, &by_uuid, &Dropped::new()),
            [Match::Known(1), unknown(Some(2), false, &[2])]
        );
    }

    #[test]
    fn whoever_is_one_here_and_two_there_is_chosen() {
        let (own, further) = (there("Anna", None), there("Anna B", None));
        let by_uuid = ByUuid::from([(own.uuid, (1, true)), (further.uuid, (1, false))]);
        let known = [here(1, "Anna", None)];
        let package = [own, further];
        // The one she was made from is her, the other has to be said.
        assert_eq!(
            matches(&package, &known, &by_uuid, &Dropped::new()),
            [Match::Known(1), unknown(None, true, &[])]
        );
        let by_uuid = by_uuid
            .into_iter()
            .map(|(uuid, (id, _))| (uuid, (id, false)));
        let found = matches(&package, &known, &by_uuid.collect(), &Dropped::new());
        let may_be = Match::Unknown {
            suggested: None,
            open: true,
            candidates: vec![(1, true)],
        };
        assert_eq!(found, [may_be.clone(), may_be]);
    }

    #[test]
    fn whoever_is_two_here_and_one_there_is_chosen() {
        let mut anna = there("Anna", None);
        anna.further = vec![new_uuid(), new_uuid()];
        let by_uuid = ByUuid::from([(anna.further[0], (1, true)), (anna.further[1], (2, true))]);
        let known = [here(1, "Anna", None), here(2, "Anne", None)];
        let found = matches(&[anna], &known, &by_uuid, &Dropped::new());
        let candidates = vec![(1, true), (2, true)];
        let (suggested, open) = (None, true);
        assert_eq!(
            found,
            [Match::Unknown {
                suggested,
                open,
                candidates
            }]
        );
    }

    #[test]
    fn whoever_was_disconnected_is_asked_about_until_it_is_said() {
        // There both are one, by its own UUID or a further one.
        let (own, other) = (new_uuid(), new_uuid());
        let known = [here(1, "Tom", None), here(2, "Thomas", None)];
        let dropped = Dropped::from([(other, vec![1])]);
        let by_uuid = ByUuid::from([(own, (1, true))]);
        for (uuid, further) in [(own, other), (other, own)] {
            let one = || {
                let mut one = there("Thomas", None);
                (one.uuid, one.further) = (uuid, vec![further]);
                one
            };
            let found = matches(&[one()], &known, &by_uuid, &dropped);
            let in_doubt = Match::Unknown {
                suggested: None,
                open: true,
                candidates: vec![(1, true), (2, false)],
            };
            assert_eq!(found, [in_doubt]);
            // A new one gets the UUID nobody has as its own.
            let new = BTreeMap::from([(uuid, None)]);
            let who = chosen(&[one()], &known, &found, &by_uuid, &new).unwrap();
            assert_eq!((who[0].id, who[0].own), (None, other));

            // The other one here has it since.
            let mut by_uuid = by_uuid.clone();
            by_uuid.insert(other, (2, false));
            let found = matches(&[one()], &known, &by_uuid, &dropped);
            assert_eq!(found, [Match::Known(2)]);
        }
        // Where they are two there as well, nobody has to be asked.
        let mut both = [there("Thomas", None), there("Tom", None)];
        (both[0].uuid, both[1].uuid) = (other, own);
        let found = matches(&both, &known, &by_uuid, &dropped);
        assert_eq!(found, [unknown(Some(2), false, &[2]), Match::Known(1)]);
    }

    #[test]
    fn choices_have_to_go_together() {
        let package = [there("Anna", None), there("Ben", None), there("Carl", None)];
        let [anna, ben, carl] = [package[0].uuid, package[1].uuid, package[2].uuid];
        let known = [
            here(1, "Anna", None),
            here(2, "Ben", None),
            here(3, "Ben", None),
            here(9, "Carla", None),
        ];
        let by_uuid = ByUuid::from([(carl, (9, false))]);
        let found = matches(&package, &known, &by_uuid, &Dropped::new());
        let who = |choices: &[(Uuid, Option<i64>)]| {
            let choices = choices.iter().copied().collect();
            chosen(&package, &known, &found, &by_uuid, &choices)
                .map(|who| who.iter().map(|who| who.id).collect::<Vec<_>>())
                .map_err(|error| (error.fault, error.uuid))
        };
        assert_eq!(who(&[]), Err((ChoiceFault::Open, ben)));
        assert_eq!(who(&[(ben, None)]), Ok(vec![Some(1), None, Some(9)]));
        assert_eq!(
            who(&[(ben, Some(3)), (anna, None), (carl, Some(9))]),
            Ok(vec![None, Some(3), Some(9)])
        );
        assert_eq!(who(&[(ben, Some(1))]), Err((ChoiceFault::SameTarget, ben)));
        let nobody = Err((ChoiceFault::UnknownTarget, ben));
        assert_eq!(who(&[(ben, Some(77))]), nobody);
        let known_as_another = Err((ChoiceFault::UnknownItem, carl));
        assert_eq!(who(&[(ben, None), (carl, None)]), known_as_another);
        let stranger = new_uuid();
        let of_nobody = Err((ChoiceFault::UnknownItem, stranger));
        assert_eq!(who(&[(ben, None), (stranger, None)]), of_nobody);
    }
}
