//! Who is who across installations: the UUIDs of drivers, cars, teams,
//! series, race days and results, and what a preview needs to know before
//! another installation's state of them is taken over.
//!
//! - Every item has a random UUID (version 4) of its own from the moment it
//!   is made ([`Database::uuid`]); editing never changes it. One made here
//!   from another installation's takes over theirs ([`Database::give_uuid`]).
//! - An item made on several installations before they met has further UUIDs,
//!   theirs ([`Database::add_uuid`]). [`Database::item_of_uuid`] finds it by
//!   any of them; one UUID is of at most one item of its kind.
//! - When it was changed last ([`Database::changed_at`]) and which UUIDs
//!   were deleted here ([`Database::deleted_here`]).
//! - Which state is the newer one, here or elsewhere, by the versions it went
//!   through ([`Versions`], [`Database::changed_where`]).
//!
//! A race day is an evening, planned or begun; a round of a series and its
//! evening are one race day, and the evening holds its UUID: it outlives the
//! round when it leaves the series, and every round has one
//! ([`Database::evening_of_round`]).
//!
//! Triggers in the database keep all this, so no way to make, change or
//! delete an item goes past it; only for files beside the database, such as
//! photos, the code says so itself ([`Database::mark_changed`]). The ids the
//! database assigns stay what the program and its API go by.

use std::fmt;

use rusqlite::{OptionalExtension, params};

use crate::cars::CarId;
use crate::db::{Database, DbError};
use crate::drivers::DriverId;
use crate::evening::EveningId;
use crate::results::ResultId;
use crate::series::SeriesId;
use crate::teams::TeamId;
use crate::uuids::{Uuid, parse_uuid};

mod lineage;

pub use lineage::{ChangedWhere, MAX_VERSIONS, Taken, Versions, content_hash};

/// The time now as the database keeps it: UTC in whole seconds,
/// `2026-12-24T18:00:00Z`.
macro_rules! now {
    () => {
        "strftime('%Y-%m-%dT%H:%M:%SZ', 'now')"
    };
}
pub(crate) use now;

/// The trigger that notes an item of `$kind` in `$table` as changed when
/// one of `$column`s is another one.
macro_rules! changed {
    ($kind:literal, $table:literal, $($column:literal),+) => {
        concat!(
            "CREATE TRIGGER ", $table, "_changed AFTER UPDATE ON ", $table, "
WHEN (", $("old.", $column, ", ",)+ "0) IS NOT (", $("new.", $column, ", ",)+ "0) BEGIN
    UPDATE items SET changed_at = ", $crate::identity::now!(), " WHERE kind = '", $kind, "' AND id = new.id;
END;
"
        )
    };
}
pub(crate) use changed;

/// Lists what is in `$table` as items of `$kind`, and the triggers that
/// follow it from then on; a change is one of `$column`s.
macro_rules! follow {
    ($kind:literal, $table:literal, $($column:literal),+) => {
        concat!(
            "INSERT INTO items (kind, id) SELECT '", $kind, "', id FROM ", $table, ";
CREATE TRIGGER ", $table, "_made AFTER INSERT ON ", $table, " BEGIN
    INSERT INTO items (kind, id, changed_at) VALUES ('", $kind, "', new.id, ", now!(), ");
END;
", changed!($kind, $table, $($column),+), "CREATE TRIGGER ", $table, "_deleted AFTER DELETE ON ", $table, " BEGIN
    INSERT OR REPLACE INTO deleted_items (kind, uuid, deleted_at)
        SELECT kind, uuid, ", now!(), " FROM item_uuids WHERE kind = '", $kind, "' AND item = old.id;
    DELETE FROM items WHERE kind = '", $kind, "' AND id = old.id;
END;
"
        )
    };
}

/// A trigger that notes the item of `$kind` with an id of `$ids` as changed,
/// for what is kept of it in another table.
macro_rules! part {
    ($name:literal, $on:literal, $kind:literal, $ids:literal) => {
        concat!(
            "CREATE TRIGGER ",
            $name,
            " AFTER ",
            $on,
            " BEGIN
    UPDATE items SET changed_at = ",
            $crate::identity::now!(),
            " WHERE kind = '",
            $kind,
            "' AND id IN (",
            $ids,
            ");
END;
"
        )
    };
}
pub(crate) use part;

/// The tables of this module and the triggers that keep them. Everything
/// there gets a UUID; when it was changed last is not known.
///
/// A table made anew by a later migration loses its triggers, which that
/// migration has to make again; a column they name cannot be dropped before
/// they are.
pub(crate) const UUIDS: &str = concat!(
    "
CREATE TABLE items (
    kind TEXT NOT NULL
        CHECK (kind IN ('driver', 'car', 'team', 'series', 'race_day', 'result')),
    -- That of its own table.
    id INTEGER NOT NULL,
    changed_at TEXT,
    PRIMARY KEY (kind, id)
) STRICT;
CREATE TABLE item_uuids (
    kind TEXT NOT NULL,
    uuid TEXT NOT NULL,
    item INTEGER NOT NULL,
    -- Its own, or a further one of another installation.
    own INTEGER NOT NULL CHECK (own IN (0, 1)),
    PRIMARY KEY (kind, uuid),
    FOREIGN KEY (kind, item) REFERENCES items (kind, id) ON DELETE CASCADE
) STRICT;
CREATE INDEX item_uuids_item ON item_uuids (kind, item);
CREATE UNIQUE INDEX item_uuids_own ON item_uuids (kind, item) WHERE own;
CREATE TABLE deleted_items (
    kind TEXT NOT NULL,
    uuid TEXT NOT NULL,
    deleted_at TEXT NOT NULL,
    PRIMARY KEY (kind, uuid)
) STRICT;
CREATE TABLE item_versions (
    kind TEXT NOT NULL,
    -- Its own.
    uuid TEXT NOT NULL,
    -- A list of UUIDs, the latest last.
    versions TEXT NOT NULL,
    -- Of its content at the latest.
    hash TEXT NOT NULL,
    PRIMARY KEY (kind, uuid)
) STRICT;

CREATE TRIGGER items_made AFTER INSERT ON items BEGIN
    INSERT INTO item_uuids (kind, uuid, item, own) VALUES (new.kind,
        lower(hex(randomblob(4)) || '-' || hex(randomblob(2))
            || '-4' || substr(hex(randomblob(2)), 2)
            || '-' || substr('89ab', 1 + (random() & 3), 1) || substr(hex(randomblob(2)), 2)
            || '-' || hex(randomblob(6))),
        new.id, 1);
END;
-- Here again.
CREATE TRIGGER item_uuids_made AFTER INSERT ON item_uuids BEGIN
    DELETE FROM deleted_items WHERE kind = new.kind AND uuid = new.uuid;
END;

",
    follow!(
        "driver",
        "drivers",
        "first_name",
        "last_name",
        "short_name",
        "spoken_name",
        "birth_date",
        "guest",
        "preferred_car_id"
    ),
    follow!("car", "cars", "name", "maker", "model", "class", "scale"),
    follow!("team", "teams", "name", "short_name", "spoken_name"),
    part!(
        "team_members_made",
        "INSERT ON team_members",
        "team",
        "new.team_id"
    ),
    part!(
        "team_members_deleted",
        "DELETE ON team_members",
        "team",
        "old.team_id"
    ),
    follow!(
        "series",
        "series",
        "name",
        "kind",
        "scheme",
        "drop_results",
        "tie_break",
        "closed",
        "entrants",
        "plan"
    ),
    follow!(
        "race_day",
        "evenings",
        "name",
        "started_at",
        "finished_at",
        "state",
        "date",
        "track_id",
        "entrants",
        "plan",
        "cancelled",
        "round_id"
    ),
    part!(
        "series_rounds_changed",
        "UPDATE ON series_rounds
WHEN (old.name, old.date, old.track_id, old.race_result, old.qualifying_result)
    IS NOT (new.name, new.date, new.track_id, new.race_result, new.qualifying_result)",
        "race_day",
        "SELECT id FROM evenings WHERE round_id = new.id"
    ),
    follow!("result", "results", "document", "certificate"),
    part!(
        "run_names_made",
        "INSERT ON run_names",
        "result",
        "SELECT id FROM results WHERE run = new.run"
    ),
    part!(
        "run_names_changed",
        "UPDATE ON run_names WHEN old.name IS NOT new.name",
        "result",
        "SELECT id FROM results WHERE run = new.run"
    ),
    part!(
        "run_names_deleted",
        "DELETE ON run_names",
        "result",
        "SELECT id FROM results WHERE run = old.run"
    ),
);

/// What has a UUID in the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemKind {
    Driver,
    Car,
    Team,
    Series,
    /// An evening, and the round of a series it is.
    RaceDay,
    Result,
}

impl ItemKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            ItemKind::Driver => "driver",
            ItemKind::Car => "car",
            ItemKind::Team => "team",
            ItemKind::Series => "series",
            ItemKind::RaceDay => "race_day",
            ItemKind::Result => "result",
        }
    }
}

/// The id of something that has a UUID, which says its kind.
pub trait Item: Copy {
    const KIND: ItemKind;
    fn number(self) -> i64;
    fn from_number(id: i64) -> Self;
}

macro_rules! item {
    ($id:ident, $kind:ident) => {
        impl Item for $id {
            const KIND: ItemKind = ItemKind::$kind;
            fn number(self) -> i64 {
                self.0
            }
            fn from_number(id: i64) -> Self {
                $id(id)
            }
        }
    };
}

item!(DriverId, Driver);
item!(CarId, Car);
item!(TeamId, Team);
item!(SeriesId, Series);
item!(EveningId, RaceDay);
item!(ResultId, Result);

/// Why an item did not get a UUID.
#[derive(Debug)]
pub enum UuidError {
    UnknownItem,
    /// Another item of the kind has it, by its id.
    Taken(i64),
    Db(DbError),
}

impl fmt::Display for UuidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UuidError::UnknownItem => f.write_str("no such item"),
            UuidError::Taken(id) => write!(f, "the UUID is that of {id}"),
            UuidError::Db(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for UuidError {}

impl From<DbError> for UuidError {
    fn from(error: DbError) -> Self {
        UuidError::Db(error)
    }
}

impl From<rusqlite::Error> for UuidError {
    fn from(error: rusqlite::Error) -> Self {
        UuidError::Db(error.into())
    }
}

/// The UUID in column `index` of `row`.
fn uuid_column(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<Uuid> {
    let text: String = row.get(index)?;
    parse_uuid(&text).ok_or_else(|| {
        let kind = rusqlite::types::Type::Text;
        rusqlite::Error::FromSqlConversionFailure(index, kind, "not a UUID".into())
    })
}

/// UUIDs.
impl Database {
    /// The UUID of its own that `item` has; `None` if there is no such item.
    pub fn uuid(&self, item: impl Item) -> Result<Option<Uuid>, DbError> {
        Ok(self.uuids_of(item, true)?.pop())
    }

    /// The further UUIDs of `item`, by which other installations know it.
    pub fn further_uuids(&self, item: impl Item) -> Result<Vec<Uuid>, DbError> {
        self.uuids_of(item, false)
    }

    fn uuids_of<I: Item>(&self, item: I, own: bool) -> Result<Vec<Uuid>, DbError> {
        let uuids = self
            .conn()
            .prepare_cached(
                "SELECT uuid FROM item_uuids WHERE kind = ?1 AND item = ?2 AND own = ?3
                 ORDER BY uuid",
            )?
            .query_map(params![I::KIND.as_str(), item.number(), own], |row| {
                uuid_column(row, 0)
            })?
            .collect::<Result<_, _>>()?;
        Ok(uuids)
    }

    /// The item with `uuid`, its own or a further one.
    pub fn item_of_uuid<I: Item>(&self, uuid: Uuid) -> Result<Option<I>, DbError> {
        let item = self
            .conn()
            .prepare_cached("SELECT item FROM item_uuids WHERE kind = ?1 AND uuid = ?2")?
            .query_row(params![I::KIND.as_str(), uuid.to_string()], |row| {
                row.get(0).map(I::from_number)
            })
            .optional()?;
        Ok(item)
    }

    /// The items with any of `uuids`, each once, in the order found. More
    /// than one means that what is one item elsewhere is several here.
    pub fn items_of_uuids<I: Item>(&self, uuids: &[Uuid]) -> Result<Vec<I>, DbError> {
        let mut items: Vec<I> = Vec::new();
        for &uuid in uuids {
            if let Some(item) = self.item_of_uuid::<I>(uuid)?
                && items.iter().all(|found| found.number() != item.number())
            {
                items.push(item);
            }
        }
        Ok(items)
    }

    /// Makes `uuid` the own one of `item`, just made here from that of
    /// another installation, in place of the one it was made with. Not for
    /// an item others may know already: they would not find it any more.
    pub fn give_uuid<I: Item>(&self, item: I, uuid: Uuid) -> Result<(), UuidError> {
        self.atomically(|db| {
            db.conn().execute(
                "DELETE FROM item_uuids WHERE kind = ?1 AND item = ?2 AND own",
                params![I::KIND.as_str(), item.number()],
            )?;
            db.insert_uuid(item, uuid, true)
        })
    }

    /// Notes `uuid` as a further one of `item`: another installation made
    /// the same driver, car or team, as race control says. Once more changes
    /// nothing.
    pub fn add_uuid<I: Item>(&self, item: I, uuid: Uuid) -> Result<(), UuidError> {
        match self.item_of_uuid::<I>(uuid)? {
            Some(there) if there.number() == item.number() => Ok(()),
            _ => self.insert_uuid(item, uuid, false),
        }
    }

    fn insert_uuid<I: Item>(&self, item: I, uuid: Uuid, own: bool) -> Result<(), UuidError> {
        if let Some(other) = self.item_of_uuid::<I>(uuid)? {
            return Err(UuidError::Taken(other.number()));
        }
        let inserted = self.conn().execute(
            "INSERT INTO item_uuids (kind, uuid, item, own)
             SELECT kind, ?3, id, ?4 FROM items WHERE kind = ?1 AND id = ?2",
            params![I::KIND.as_str(), item.number(), uuid.to_string(), own],
        )?;
        if inserted == 0 {
            return Err(UuidError::UnknownItem);
        }
        // Said to be the same again.
        self.conn().execute(
            "DELETE FROM dropped_uuids WHERE kind = ?1 AND item = ?2 AND uuid = ?3",
            params![I::KIND.as_str(), item.number(), uuid.to_string()],
        )?;
        Ok(())
    }

    /// Takes the further UUID `uuid` from `item`, for somebody else to have
    /// it; its own one stays. That it had it is kept, as what was driven
    /// here is still about it. Answers whether it had it.
    pub fn remove_uuid<I: Item>(&self, item: I, uuid: Uuid) -> Result<bool, DbError> {
        self.atomically(|db| {
            let uuid = uuid.to_string();
            let which = params![I::KIND.as_str(), item.number(), uuid];
            db.conn().execute(
                "INSERT OR IGNORE INTO dropped_uuids (kind, item, uuid, asks)
                     SELECT kind, item, uuid, 0 FROM item_uuids
                     WHERE kind = ?1 AND item = ?2 AND uuid = ?3 AND NOT own",
                which,
            )?;
            let removed = db.conn().execute(
                "DELETE FROM item_uuids WHERE kind = ?1 AND item = ?2 AND uuid = ?3 AND NOT own",
                which,
            )?;
            Ok(removed > 0)
        })
    }

    /// Whether `item` has further UUIDs: another installation knows it by
    /// one of its own.
    pub fn is_connected<I: Item>(&self, item: I) -> Result<bool, DbError> {
        let connected = self
            .conn()
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM item_uuids
                     WHERE kind = ?1 AND item = ?2 AND NOT own)",
            )?
            .query_row(params![I::KIND.as_str(), item.number()], |row| row.get(0))?;
        Ok(connected)
    }

    /// Takes every further UUID from `item`: it is not the same as what
    /// others have under them. They are kept as dropped, since others may
    /// go on saying that it is, by its own UUID: whoever comes with one of
    /// them is asked about.
    pub fn disconnect<I: Item>(&self, item: I) -> Result<(), DbError> {
        self.atomically(|db| {
            for sql in [
                "INSERT OR REPLACE INTO dropped_uuids (kind, item, uuid, asks)
                     SELECT kind, item, uuid, 1 FROM item_uuids
                     WHERE kind = ?1 AND item = ?2 AND NOT own",
                "DELETE FROM item_uuids WHERE kind = ?1 AND item = ?2 AND NOT own",
            ] {
                let item = params![I::KIND.as_str(), item.number()];
                db.conn().execute(sql, item)?;
            }
            Ok(())
        })
    }

    /// The items that had `uuid` once; `asks`: only those
    /// [disconnected](Self::disconnect) by hand.
    pub(crate) fn dropped_from<I: Item>(&self, uuid: Uuid, asks: bool) -> Result<Vec<I>, DbError> {
        let items = self
            .conn()
            .prepare_cached(
                "SELECT item FROM dropped_uuids WHERE kind = ?1 AND uuid = ?2 AND asks >= ?3
                 ORDER BY item",
            )?
            .query_map(params![I::KIND.as_str(), uuid.to_string(), asks], |row| {
                row.get(0).map(I::from_number)
            })?
            .collect::<Result<_, _>>()?;
        Ok(items)
    }

    /// Makes every UUID of `from`, about to be deleted, a further one of
    /// `to`, which takes its place and went on from its versions: whoever
    /// knows `from` finds `to`.
    pub(crate) fn pass_uuids_on<I: Item>(&self, from: I, to: I) -> Result<(), DbError> {
        self.pass_versions_on(from, to)?;
        self.conn().execute(
            "UPDATE item_uuids SET item = ?3, own = 0 WHERE kind = ?1 AND item = ?2",
            params![I::KIND.as_str(), from.number(), to.number()],
        )?;
        Ok(())
    }
}

/// Changes and deletions.
impl Database {
    /// When `item` was changed last, in UTC (`2026-12-24T18:00:00Z`): made,
    /// edited or driven. `None` if that is not known, as it was before the
    /// database kept it, or if there is no such item.
    pub fn changed_at<I: Item>(&self, item: I) -> Result<Option<String>, DbError> {
        let at = self
            .conn()
            .query_row(
                "SELECT changed_at FROM items WHERE kind = ?1 AND id = ?2",
                params![I::KIND.as_str(), item.number()],
                |row| row.get(0),
            )
            .optional()?;
        Ok(at.flatten())
    }

    /// Notes that `item` was changed now, for what the database does not
    /// see: its photo, image or melody.
    pub fn mark_changed<I: Item>(&self, item: I) -> Result<(), DbError> {
        self.conn().execute(
            concat!(
                "UPDATE items SET changed_at = ",
                now!(),
                " WHERE kind = ?1 AND id = ?2"
            ),
            params![I::KIND.as_str(), item.number()],
        )?;
        Ok(())
    }

    /// Notes that `item` was changed last at `at` (UTC, as
    /// [`changed_at`](Self::changed_at) gives it), where its state was taken
    /// from another installation. Every change here sets the time to now, so
    /// this comes last.
    pub fn set_changed_at<I: Item>(&self, item: I, at: Option<&str>) -> Result<(), DbError> {
        self.conn().execute(
            "UPDATE items SET changed_at = ?3 WHERE kind = ?1 AND id = ?2",
            params![I::KIND.as_str(), item.number(), at],
        )?;
        Ok(())
    }

    /// When the item of `kind` with `uuid`, its own or a further one, was
    /// deleted here, in UTC; `None` if it was not, or is here again.
    pub fn deleted_here(&self, kind: ItemKind, uuid: Uuid) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .prepare_cached("SELECT deleted_at FROM deleted_items WHERE kind = ?1 AND uuid = ?2")?
            .query_row(params![kind.as_str(), uuid.to_string()], |row| row.get(0))
            .optional()?)
    }
}

#[cfg(test)]
pub(crate) mod tests;
