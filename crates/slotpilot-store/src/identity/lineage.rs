//! Which state of an item is the newer one, between any number of
//! installations.
//!
//! Every state of an item that goes to another installation has a random
//! version id, and the item keeps those it went through, the latest last
//! ([`Versions`]); they travel with it. Whoever has the latest version of
//! another in the own list has seen that state and went on from it. So a
//! change made elsewhere from an older state is never taken for a newer one,
//! whatever went where in between.
//!
//! The hash of the content ([`content_hash`]) tells whether the item was
//! changed here since its latest version. It is of this installation alone:
//! the content names other items by the UUIDs they have here.

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

use super::{Item, ItemKind, UuidError};
use crate::db::{Database, DbError};
use crate::uuids::{Uuid, new_uuid, parse_uuid};

/// How many versions of an item are kept, the latest ones. Whoever stayed
/// behind for longer is asked.
pub const MAX_VERSIONS: usize = 200;

/// The versions an item went through, each once, the latest last; at most
/// [`MAX_VERSIONS`]. In a file a list of UUIDs, of which the latest are read
/// if there are more.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Versions(Vec<Uuid>);

impl Versions {
    /// `versions` in their order, one named twice where it comes last.
    pub fn new(versions: impl IntoIterator<Item = Uuid, IntoIter: DoubleEndedIterator>) -> Self {
        let mut latest = Vec::new();
        for version in versions.into_iter().rev() {
            if latest.len() == MAX_VERSIONS {
                break;
            }
            if !latest.contains(&version) {
                latest.push(version);
            }
        }
        latest.reverse();
        Self(latest)
    }

    pub fn latest(&self) -> Option<Uuid> {
        self.0.last().copied()
    }

    fn has(&self, version: Option<Uuid>) -> bool {
        version.is_some_and(|version| self.0.contains(&version))
    }

    /// These with those of `older` they do not have before them.
    pub(super) fn after(&self, older: &Versions) -> Versions {
        let new = older.0.iter().filter(|version| !self.0.contains(version));
        Versions::new(new.chain(&self.0).copied().collect::<Vec<_>>())
    }

    fn with(&self, version: Uuid) -> Versions {
        Versions::new([self.0.as_slice(), &[version]].concat())
    }
}

impl Serialize for Versions {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(Uuid::to_string))
    }
}

impl<'de> Deserialize<'de> for Versions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let texts = Vec::<String>::deserialize(deserializer)?;
        let latest = &texts[texts.len().saturating_sub(MAX_VERSIONS)..];
        let read = |text: &String| {
            parse_uuid(text).ok_or_else(|| serde::de::Error::custom("a version is not a UUID"))
        };
        let versions = latest.iter().map(read).collect::<Result<Vec<_>, _>>()?;
        Ok(Self::new(versions))
    }
}

/// Where an item was changed, as its state here compares with one from
/// another installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangedWhere {
    /// Both have the same, whatever happened since.
    Nowhere,
    /// Only here: they have nothing newer, what is here stays.
    Here,
    /// Only there: theirs went on from what is here and is taken.
    There,
    /// On both sides, or they never had a state in common: somebody has to
    /// decide.
    Both,
}

/// What became of an item another installation's state came for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// Nothing: both have the same ([`ChangedWhere::Nowhere`]).
    Same,
    /// Theirs is here now, also for an item just made from it.
    Theirs,
    /// What is here stayed.
    Ours,
}

/// The versions of an item here and the hash of its content at the latest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Lineage {
    pub versions: Versions,
    pub hash: String,
}

impl Lineage {
    /// The item as it is, `hash`, as a version to be sent: the latest, or a
    /// new one if it was changed since or has none.
    fn sent(here: Option<Lineage>, hash: &str) -> Lineage {
        match here {
            Some(here) if here.hash == hash && here.versions.latest().is_some() => here,
            here => Lineage {
                versions: here.unwrap_or_default().versions.with(new_uuid()),
                hash: hash.to_owned(),
            },
        }
    }

    /// Compares the item `here`, now with the hash `now`, with `theirs`,
    /// whose content has the hash `there`.
    fn compare(here: Option<&Lineage>, now: &str, theirs: &Versions, there: &str) -> ChangedWhere {
        if now == there {
            return ChangedWhere::Nowhere;
        }
        let Some(here) = here else {
            return ChangedWhere::Both;
        };
        if here.versions.latest_is_beyond(theirs) {
            ChangedWhere::Here
        } else if theirs.latest_is_beyond(&here.versions) && here.hash == now {
            ChangedWhere::There
        } else {
            ChangedWhere::Both
        }
    }

    /// The versions once it is decided what became of the item, whose content
    /// now has the hash `now`: those of both. The latest is
    ///
    /// - theirs where theirs was taken or is the same;
    /// - the one here where they had nothing newer;
    /// - a new one where one of two states was chosen over the other, or an
    ///   older one over the newer, so that everyone else takes it unasked.
    fn settled(here: Option<Lineage>, theirs: &Versions, taken: Taken, now: &str) -> Lineage {
        let here = here.unwrap_or_default();
        let known = here.versions.has(theirs.latest());
        let ours_latest = here.versions.after(theirs);
        let theirs_latest = theirs.after(&here.versions);
        let is_now = |versions| Lineage {
            versions,
            hash: now.to_owned(),
        };
        let same_latest = theirs.latest().is_some() && theirs.latest() == here.versions.latest();
        match taken {
            Taken::Same | Taken::Theirs if same_latest => is_now(ours_latest),
            Taken::Same | Taken::Theirs if !known && theirs.latest().is_some() => {
                is_now(theirs_latest)
            }
            // The hash stays: what was changed here since is still to be sent.
            Taken::Same => Lineage {
                versions: ours_latest,
                ..here
            },
            Taken::Ours if here.versions.latest_is_beyond(theirs) => Lineage {
                versions: ours_latest,
                ..here
            },
            Taken::Theirs | Taken::Ours => is_now(ours_latest.with(new_uuid())),
        }
    }
}

impl Default for Lineage {
    /// Of an item never sent: no content has this hash.
    fn default() -> Self {
        Self {
            versions: Versions::default(),
            hash: String::new(),
        }
    }
}

impl Versions {
    /// Whether these went on from the latest of `other`, or are at the same.
    fn latest_is_beyond(&self, other: &Versions) -> bool {
        self.has(other.latest()) && (self.latest() == other.latest() || !other.has(self.latest()))
    }
}

/// The hash of an item's content, in the form it has in the file that is
/// sent.
///
/// Only what a user changes belongs in `content`: neither when it was
/// changed nor its versions, its further UUIDs or an id of this database.
/// What it refers to is named by the UUID it has here, so what comes from
/// elsewhere is translated first. A field added later must be left out while
/// it has its default, or everything sent before looks changed.
pub fn content_hash(content: &impl Serialize) -> String {
    let json = serde_json::to_string(content).expect("plain data serializes");
    let hash = Sha256::digest(json.as_bytes());
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Versions.
///
/// `now` and `there` are the [`content_hash`] of the item here and of theirs.
impl Database {
    /// The versions to send with `item`. If it was changed since the latest,
    /// or never sent, what it is now becomes a new one.
    pub fn versions_to_send<I: Item>(&self, item: I, now: &str) -> Result<Versions, UuidError> {
        self.atomically(|db| {
            let uuid = db.uuid(item)?.ok_or(UuidError::UnknownItem)?;
            Ok(db.versions_to_send_of(I::KIND, uuid, now)?)
        })
    }

    /// As [`versions_to_send`](Self::versions_to_send), for the item of
    /// `kind` whose own UUID is `uuid`, which may be deleted since.
    pub(crate) fn versions_to_send_of(
        &self,
        kind: ItemKind,
        uuid: Uuid,
        now: &str,
    ) -> Result<Versions, DbError> {
        let before = self.lineage(kind, uuid)?;
        let sent = Lineage::sent(before.clone(), now);
        if before.as_ref() != Some(&sent) {
            self.save_lineage(kind, uuid, &sent)?;
        }
        Ok(sent.versions)
    }

    /// Where `item` was changed: here or `there`, where it has the versions
    /// `theirs`. Changes nothing.
    pub fn changed_where<I: Item>(
        &self,
        item: I,
        now: &str,
        theirs: &Versions,
        there: &str,
    ) -> Result<ChangedWhere, UuidError> {
        let uuid = self.uuid(item)?.ok_or(UuidError::UnknownItem)?;
        let here = self.lineage(I::KIND, uuid)?;
        Ok(Lineage::compare(here.as_ref(), now, theirs, there))
    }

    /// Whether `item`, now with the hash `now`, went on from the state of
    /// another installation with the versions `theirs`, so that theirs is an
    /// old one.
    pub(crate) fn is_newer_here<I: Item>(
        &self,
        item: I,
        now: &str,
        theirs: &Versions,
    ) -> Result<bool, UuidError> {
        let uuid = self.uuid(item)?.ok_or(UuidError::UnknownItem)?;
        let here = self.lineage(I::KIND, uuid)?.unwrap_or_default();
        let same = here.versions.latest() == theirs.latest() && here.hash == now;
        Ok(here.versions.latest_is_beyond(theirs) && !same)
    }

    /// Whether `item` and another with the versions `theirs` ever had a
    /// state in common. Not so for two made apart.
    pub(crate) fn have_met<I: Item>(&self, item: I, theirs: &Versions) -> Result<bool, DbError> {
        let Some(uuid) = self.uuid(item)? else {
            return Ok(false);
        };
        let here = self.lineage(I::KIND, uuid)?.unwrap_or_default();
        Ok(theirs
            .0
            .iter()
            .any(|version| here.versions.has(Some(*version))))
    }

    /// Notes what became of `item` when a state of it with the versions
    /// `theirs` came, once it is written; `now` is of what is here then.
    pub fn settle_versions<I: Item>(
        &self,
        item: I,
        now: &str,
        theirs: &Versions,
        taken: Taken,
    ) -> Result<(), UuidError> {
        self.atomically(|db| {
            let uuid = db.uuid(item)?.ok_or(UuidError::UnknownItem)?;
            let settled = Lineage::settled(db.lineage(I::KIND, uuid)?, theirs, taken, now);
            db.save_lineage(I::KIND, uuid, &settled)?;
            Ok(())
        })
    }

    /// Hands the versions of `from` on to `to`, which takes its place: `to`
    /// went on from them.
    pub(super) fn pass_versions_on<I: Item>(&self, from: I, to: I) -> Result<(), DbError> {
        let (Some(from), Some(to)) = (self.uuid(from)?, self.uuid(to)?) else {
            return Ok(());
        };
        let Some(before) = self.lineage(I::KIND, from)? else {
            return Ok(());
        };
        let lineage = match self.lineage(I::KIND, to)? {
            Some(own) => Lineage {
                versions: own.versions.after(&before.versions),
                ..own
            },
            None => before,
        };
        self.save_lineage(I::KIND, to, &lineage)
    }

    /// Of the item with `uuid`, its own one.
    fn lineage(&self, kind: ItemKind, uuid: Uuid) -> Result<Option<Lineage>, DbError> {
        let row: Option<(String, String)> = self
            .conn()
            .prepare_cached(
                "SELECT versions, hash FROM item_versions WHERE kind = ?1 AND uuid = ?2",
            )?
            .query_row(params![kind.as_str(), uuid.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        // Versions nobody can read are none: whoever has others is asked.
        Ok(row.map(|(versions, hash)| Lineage {
            versions: serde_json::from_str(&versions).unwrap_or_default(),
            hash,
        }))
    }

    fn save_lineage(&self, kind: ItemKind, uuid: Uuid, lineage: &Lineage) -> Result<(), DbError> {
        let versions = serde_json::to_string(&lineage.versions).expect("UUIDs serialize");
        self.conn()
            .prepare_cached(
                "INSERT OR REPLACE INTO item_versions (kind, uuid, versions, hash)
                 VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![
                kind.as_str(),
                uuid.to_string(),
                versions,
                lineage.hash
            ])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
