use std::collections::BTreeSet;

use serde_json::json;

use super::*;
use crate::drivers::{DriverId, DriverInput};

fn hash(content: &str) -> String {
    content_hash(&json!({ "name": content }))
}

/// A driver as a file brings them.
struct Package {
    uuids: Vec<Uuid>,
    name: String,
    versions: Versions,
}

/// An installation with one driver, whose content is their name.
struct Track {
    db: Database,
}

impl Track {
    /// One with a driver of its own.
    fn with(name: &str) -> Self {
        let track = Self {
            db: Database::open_in_memory().unwrap(),
        };
        let driver = DriverInput::named(name, "ABC");
        track.db.create_driver(&driver).unwrap();
        track
    }

    /// One that has the driver from `package` only.
    fn from(package: &Package) -> Self {
        let track = Self::with(&package.name);
        track.db.give_uuid(DriverId(1), package.uuids[0]).unwrap();
        track.settle(package, Taken::Theirs);
        track
    }

    fn name(&self) -> String {
        self.db.driver(DriverId(1)).unwrap().unwrap().name.full()
    }

    fn change(&self, name: &str) {
        let input = DriverInput::named(name, "ABC");
        self.db.update_driver(DriverId(1), &input).unwrap();
    }

    fn export(&self) -> Package {
        let anna = DriverId(1);
        let mut uuids = vec![self.db.uuid(anna).unwrap().unwrap()];
        uuids.extend(self.db.further_uuids(anna).unwrap());
        let name = self.name();
        let versions = self.db.versions_to_send(anna, &hash(&name)).unwrap();
        // As a file holds them.
        let versions = serde_json::to_string(&versions).unwrap();
        Package {
            uuids,
            name,
            versions: serde_json::from_str(&versions).unwrap(),
        }
    }

    fn compare(&self, package: &Package) -> ChangedWhere {
        let (now, there) = (hash(&self.name()), hash(&package.name));
        self.db
            .changed_where(DriverId(1), &now, &package.versions, &there)
            .unwrap()
    }

    fn settle(&self, package: &Package, taken: Taken) {
        if taken == Taken::Theirs {
            self.change(&package.name);
        }
        let now = hash(&self.name());
        self.db
            .settle_versions(DriverId(1), &now, &package.versions, taken)
            .unwrap();
    }

    /// Imports what needs no question and answers where it was changed.
    fn import(&self, package: &Package) -> ChangedWhere {
        let found = self.db.items_of_uuids::<DriverId>(&package.uuids).unwrap();
        assert_eq!(found, [DriverId(1)]);
        let changed = self.compare(package);
        match changed {
            ChangedWhere::Nowhere => self.settle(package, Taken::Same),
            ChangedWhere::Here => self.settle(package, Taken::Ours),
            ChangedWhere::There => self.settle(package, Taken::Theirs),
            ChangedWhere::Both => {}
        }
        changed
    }
}

#[test]
fn a_change_from_an_older_state_never_passes_for_the_newer_one() {
    let a = Track::with("S0");
    let b = Track::from(&a.export());
    a.change("S2");
    let c = Track::from(&a.export());
    b.change("S1");
    assert_eq!(a.import(&b.export()), ChangedWhere::Both);
    assert_eq!(a.name(), "S2", "nothing is lost unasked");
    // Nor on the third one, which never met B.
    assert_eq!(c.import(&b.export()), ChangedWhere::Both);
}

#[test]
fn a_series_goes_round_without_a_question() {
    let a = Track::with("A1");
    let b = Track::from(&a.export());
    b.change("B1");
    let c = Track::from(&b.export());
    c.change("C1");
    assert_eq!(a.import(&c.export()), ChangedWhere::There);
    assert_eq!(a.name(), "C1");
    a.change("A2");
    assert_eq!(b.import(&a.export()), ChangedWhere::There);
    assert_eq!(b.name(), "A2");
    // An old package that comes late brings nothing newer.
    let old = c.export();
    b.change("B2");
    assert_eq!(b.import(&old), ChangedWhere::Here);
    assert_eq!(b.name(), "B2");
    // And what was changed here since still goes on.
    assert_eq!(c.import(&b.export()), ChangedWhere::There);
    assert_eq!(c.name(), "B2");
    assert_eq!(a.import(&c.export()), ChangedWhere::There);
    assert_eq!(b.import(&a.export()), ChangedWhere::Nowhere);
    assert_eq!(a.name(), "B2");
}

#[test]
fn a_conflict_is_decided_once() {
    for taken in [Taken::Ours, Taken::Theirs] {
        let a = Track::with("S0");
        let b = Track::from(&a.export());
        let c = Track::from(&a.export());
        a.change("Ours");
        let d = Track::from(&a.export());
        b.change("Theirs");
        let package = b.export();
        assert_eq!(a.import(&package), ChangedWhere::Both);
        assert_eq!(a.import(&package), ChangedWhere::Both, "not decided yet");
        a.settle(&package, taken);
        let decided = a.name();
        // The same package again asks nothing.
        let again = a.import(&package);
        assert!(matches!(again, ChangedWhere::Here | ChangedWhere::Nowhere));
        assert_eq!(a.name(), decided);
        // Nor does what was decided, wherever it comes: to who had the
        // other state, the one before, or the one here.
        for track in [&b, &c, &d] {
            let changed = track.import(&a.export());
            assert_ne!(changed, ChangedWhere::Both, "{taken:?}");
            assert_eq!(track.name(), decided);
            assert_eq!(a.import(&track.export()), ChangedWhere::Nowhere);
        }
        // Unless it was changed there once more.
        b.change("Later");
        a.change("Later too");
        assert_eq!(b.import(&a.export()), ChangedWhere::Both);
    }
}

#[test]
fn drivers_matched_by_name_have_no_version_in_common() {
    let a = Track::with("Anna");
    let b = Track::with("Anna Schmidt");
    let package = b.export();
    a.db.add_uuid(DriverId(1), package.uuids[0]).unwrap();
    assert_eq!(a.import(&package), ChangedWhere::Both);
    a.settle(&package, Taken::Ours);
    assert_eq!(b.import(&a.export()), ChangedWhere::There);
    assert_eq!(b.name(), "Anna");
    b.change("Anna Berg");
    assert_eq!(a.import(&b.export()), ChangedWhere::There);
    assert_eq!(a.name(), "Anna Berg");

    // The same on both sides from the start: no question then or later.
    let (a, b) = (Track::with("Anna"), Track::with("Anna"));
    a.export();
    let package = b.export();
    a.db.add_uuid(DriverId(1), package.uuids[0]).unwrap();
    assert_eq!(a.import(&package), ChangedWhere::Nowhere);
    b.change("Anna Berg");
    assert_eq!(a.import(&b.export()), ChangedWhere::There);
}

#[test]
fn the_same_change_on_both_sides_is_none() {
    let a = Track::with("S0");
    let b = Track::from(&a.export());
    a.change("S1");
    b.change("S1");
    assert_eq!(a.import(&b.export()), ChangedWhere::Nowhere);
    assert_eq!(b.import(&a.export()), ChangedWhere::Nowhere);
    a.change("S2");
    assert_eq!(b.import(&a.export()), ChangedWhere::There);
}

#[test]
fn a_state_set_back_to_an_earlier_one_goes_on_as_a_change() {
    let a = Track::with("S0");
    let old = a.export();
    a.change("S1");
    let b = Track::from(&a.export());
    a.change("S0");
    // The old package looks the same and must not hide the change.
    assert_eq!(a.import(&old), ChangedWhere::Nowhere);
    assert_eq!(b.import(&a.export()), ChangedWhere::There);
    assert_eq!(b.name(), "S0");
    // So does an older state taken by choice over the newer one here.
    b.change("S2");
    let c = Track::from(&b.export());
    b.settle(&old, Taken::Theirs);
    assert_eq!(b.name(), "S0");
    assert_eq!(c.import(&b.export()), ChangedWhere::There);
    assert_eq!(c.name(), "S0");
}

#[test]
fn an_unchanged_item_keeps_its_version() {
    let a = Track::with("S0");
    let first = a.export().versions;
    assert_eq!(first.0.len(), 1);
    assert_eq!(a.export().versions, first);
    a.change("S1");
    let second = a.export().versions;
    assert_eq!((second.0.len(), second.0[0]), (2, first.0[0]));
    let gone = a.db.versions_to_send(DriverId(9), "hash");
    assert!(matches!(gone, Err(UuidError::UnknownItem)));
}

fn ids(numbers: &[u128]) -> Versions {
    Versions::new(
        numbers
            .iter()
            .copied()
            .map(Uuid::from_u128)
            .collect::<Vec<_>>(),
    )
}

#[test]
fn lineages_are_compared_by_who_knows_whose_latest_version() {
    use ChangedWhere::{Both, Here, Nowhere, There};
    // (here, changed since, there): different content.
    for (here, changed, there, wanted) in [
        (&[1_u128, 2][..], false, &[1_u128][..], Here),
        (&[1, 2], true, &[1], Here),
        (&[1], true, &[1], Here),
        (&[1], false, &[1], Here),
        (&[1], false, &[1, 2], There),
        (&[1], true, &[1, 2], Both),
        (&[1, 2], false, &[1, 3], Both),
        (&[1, 2], true, &[1, 3], Both),
        // Both know the other's latest: no telling which is newer.
        (&[1, 2], false, &[2, 1], Both),
        (&[1, 2], true, &[2, 1], Both),
        (&[1], false, &[2], Both),
        (&[1], false, &[], Both),
        (&[], false, &[1], Both),
        (&[], false, &[], Both),
    ] {
        let lineage = Lineage {
            versions: ids(here),
            hash: "then".to_owned(),
        };
        let now = if changed { "now" } else { "then" };
        let compared = Lineage::compare(Some(&lineage), now, &ids(there), "there");
        assert_eq!(compared, wanted, "{here:?} {changed} {there:?}");
        let same = Lineage::compare(Some(&lineage), now, &ids(there), now);
        assert_eq!(same, Nowhere);
    }
    assert_eq!(Lineage::compare(None, "a", &ids(&[1]), "b"), Both);
    assert_eq!(Lineage::compare(None, "a", &ids(&[1]), "a"), Nowhere);
}

#[test]
fn versions_are_bounded_and_read_as_uuids_only() {
    let many: Vec<_> = (0..1000).collect();
    let latest = ids(&many);
    assert_eq!(latest, ids(&many[800..]));
    assert_eq!(latest.0.len(), MAX_VERSIONS);
    assert_eq!(ids(&[1, 2, 1, 3, 2]), ids(&[1, 3, 2]));

    let more: Vec<_> = many
        .iter()
        .map(|n| Uuid::from_u128(*n).to_string())
        .collect();
    let read: Versions = serde_json::from_value(json!(more)).unwrap();
    assert_eq!(read, latest);
    for bad in [json!(["x"]), json!([1]), json!({}), json!("x")] {
        assert!(serde_json::from_value::<Versions>(bad).is_err());
    }
    // Full on both sides, the latest of both is still there.
    let other: Vec<_> = (5000..5200).collect();
    let here = Lineage {
        versions: latest.clone(),
        hash: "a".to_owned(),
    };
    let settled = Lineage::settled(Some(here), &ids(&other), Taken::Theirs, "b");
    assert_eq!(settled.versions.0.len(), MAX_VERSIONS);
    assert_eq!(settled.versions.latest(), ids(&other).latest());
    assert_eq!(settled.hash, "b");
}

/// An item on one of several installations, or in a file from one, and what
/// is known of it from outside.
#[derive(Clone, Default)]
struct State {
    lineage: Option<Lineage>,
    /// The changes that made it what it is; as text it is its content.
    made_of: BTreeSet<u32>,
    /// Those and all that were given up for it by choice.
    known: BTreeSet<u32>,
}

impl State {
    fn hash(&self) -> String {
        format!("{:?}", self.made_of)
    }

    fn change(&mut self, change: u32) {
        self.made_of.insert(change);
        self.known.insert(change);
    }

    fn sent(&mut self) -> State {
        self.lineage = Some(Lineage::sent(self.lineage.take(), &self.hash()));
        self.clone()
    }
}

/// Whatever goes where, however late, also between installations set back to
/// a backup: what is replaced unasked was known to the state that replaces it.
#[test]
fn nothing_is_lost_unasked_whatever_goes_where() {
    // A sequence without chance, so a failure is there again.
    let mut seed = 1_u64;
    let mut below = |limit: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).unwrap() % limit
    };
    let mut seen = [0; 4];
    for _ in 0..500 {
        let mut tracks: [State; 4] = Default::default();
        let mut backups = tracks.clone();
        let mut files: Vec<State> = Vec::new();
        for step in 0..60 {
            let at = below(tracks.len());
            match below(8) {
                0 | 1 => tracks[at].change(step),
                2 | 3 => files.push(tracks[at].sent()),
                4 if below(4) == 0 => tracks[at] = backups[at].clone(),
                4 => backups[at] = tracks[at].clone(),
                _ if files.is_empty() => {}
                _ => {
                    let theirs = files[below(files.len())].clone();
                    let versions = theirs.lineage.as_ref().unwrap().versions.clone();
                    let here = &mut tracks[at];
                    let (now, there) = (here.hash(), theirs.hash());
                    let changed = Lineage::compare(here.lineage.as_ref(), &now, &versions, &there);
                    let taken = match changed {
                        ChangedWhere::Nowhere => Taken::Same,
                        ChangedWhere::Here => {
                            assert!(theirs.made_of.is_subset(&here.known));
                            Taken::Ours
                        }
                        ChangedWhere::There => {
                            assert!(here.made_of.is_subset(&theirs.known));
                            Taken::Theirs
                        }
                        ChangedWhere::Both if below(2) == 0 => Taken::Ours,
                        ChangedWhere::Both => Taken::Theirs,
                    };
                    seen[changed as usize] += 1;
                    if taken == Taken::Theirs {
                        here.made_of.clone_from(&theirs.made_of);
                    }
                    here.known.extend(theirs.known);
                    let before = here.lineage.take();
                    here.lineage = Some(Lineage::settled(before, &versions, taken, &here.hash()));
                }
            }
        }
    }
    assert!(seen.iter().all(|count| *count > 200), "{seen:?}");
}
