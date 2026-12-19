//! What the service keeps of each extension package beside its files, in
//! the database (`extension_state`): whether it is on, and what else its
//! kind needs (`data`, a JSON object, `{}` until a kind uses it).
//!
//! A package without a row is as its kind starts
//! ([`Kind::on_by_default`]): a layout on. A row belongs to a package by
//! its id and kind; one of another kind than the package with its id has
//! no effect on it, and is replaced once the package is switched.
//!
//! A row is removed only when its package is deleted through the service
//! ([`crate::Extensions::delete`]), never by itself: a folder that cannot
//! be read for a moment, or a package removed by hand, must not lose what
//! was kept of it. A row without a package has no effect while there is
//! none, and holds again for a package of its id and kind that comes
//! back. Being in the database, the rows are in every backup and come
//! back with it.

use std::collections::BTreeMap;

use rusqlite::{OptionalExtension, Row, params};
use serde_json::{Map, Value};

use crate::db::{Database, DbError};
use crate::extensions::Kind;

/// What is kept of one package.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionState {
    pub id: String,
    /// The kind of the package the row was written for.
    pub kind: Kind,
    pub enabled: bool,
    /// What else its kind keeps; an empty object if nothing.
    pub data: Map<String, Value>,
}

/// The rows of all packages, by id ([`Database::extension_states`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExtensionStates(BTreeMap<String, ExtensionState>);

impl ExtensionStates {
    /// The row of `id`, of whatever kind.
    pub fn get(&self, id: &str) -> Option<&ExtensionState> {
        self.0.get(id)
    }

    /// The row of `id` if it was written for a package of `kind`.
    pub fn of(&self, id: &str, kind: Kind) -> Option<&ExtensionState> {
        self.get(id).filter(|state| state.kind == kind)
    }

    /// Whether the package `id` of the kind `kind` is on: as its row says,
    /// as its kind starts without one ([`Kind::on_by_default`]).
    pub fn is_enabled(&self, id: &str, kind: Kind) -> bool {
        self.of(id, kind)
            .map_or(kind.on_by_default(), |state| state.enabled)
    }

    /// The value under `key` in the data of the row of `id` if it was
    /// written for a package of `kind`.
    pub fn data_of(&self, id: &str, kind: Kind, key: &str) -> Option<&Value> {
        self.of(id, kind)?.data.get(key)
    }

    /// Every row, by id.
    pub fn iter(&self) -> impl Iterator<Item = &ExtensionState> {
        self.0.values()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn state_of(row: &Row<'_>) -> rusqlite::Result<Option<ExtensionState>> {
    let id: String = row.get(0)?;
    let kind: String = row.get(1)?;
    let enabled: bool = row.get(2)?;
    let data: String = row.get(3)?;
    // A kind this version does not know cannot have been written by it.
    let Some(kind) = Kind::parse(&kind) else {
        return Ok(None);
    };
    // Unreadable data counts as none.
    let data = match serde_json::from_str(&data) {
        Ok(Value::Object(data)) => data,
        _ => Map::new(),
    };
    Ok(Some(ExtensionState {
        id,
        kind,
        enabled,
        data,
    }))
}

impl Database {
    /// The rows of all packages, also of those not there.
    pub fn extension_states(&self) -> Result<ExtensionStates, DbError> {
        let states = self
            .conn()
            .prepare("SELECT id, kind, enabled, data FROM extension_state")?
            .query_map([], state_of)?
            .filter_map(Result::transpose)
            .map(|state| state.map(|state| (state.id.clone(), state)))
            .collect::<Result<_, _>>()?;
        Ok(ExtensionStates(states))
    }

    /// The row of the package `id`, of whatever kind; `None` if there is
    /// none.
    pub fn extension_state(&self, id: &str) -> Result<Option<ExtensionState>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT id, kind, enabled, data FROM extension_state WHERE id = ?1",
                [id],
                state_of,
            )
            .optional()?
            .flatten())
    }

    /// Whether the package `id` of the kind `kind` is on
    /// ([`ExtensionStates::is_enabled`]).
    pub fn extension_enabled(&self, id: &str, kind: Kind) -> Result<bool, DbError> {
        let state = self.extension_state(id)?;
        Ok(state
            .filter(|state| state.kind == kind)
            .map_or(kind.on_by_default(), |state| state.enabled))
    }

    /// Keeps that the package `id` of the kind `kind` is on or off. Its
    /// data stays; a row written for another kind is replaced, its data
    /// with it. Whether the package is there and may be switched is the
    /// caller's affair ([`crate::Extensions::set_enabled`]).
    pub(crate) fn set_extension_enabled(
        &self,
        id: &str,
        kind: Kind,
        enabled: bool,
    ) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT INTO extension_state (id, kind, enabled) VALUES (?1, ?2, ?3)
             ON CONFLICT (id) DO UPDATE SET
                 enabled = excluded.enabled,
                 data = CASE WHEN kind = excluded.kind THEN data ELSE '{}' END,
                 kind = excluded.kind",
            params![id, kind.as_str(), enabled],
        )?;
        Ok(())
    }

    /// Keeps `value` under `key` in the data of the package `id` of the
    /// kind `kind`, the rest of its data and whether it is on as they are.
    /// A package without a row gets one, as its kind starts
    /// ([`Kind::on_by_default`]); a row written for another kind is
    /// replaced, its data with it. Whether the package is there and what
    /// its kind keeps is the caller's affair.
    pub fn put_extension_data(
        &self,
        id: &str,
        kind: Kind,
        key: &str,
        value: Value,
    ) -> Result<(), DbError> {
        self.atomically(|db| {
            let (enabled, mut data) = match db.extension_state(id)? {
                Some(state) if state.kind == kind => (state.enabled, state.data),
                _ => (kind.on_by_default(), Map::new()),
            };
            data.insert(key.to_owned(), value);
            let data = Value::Object(data).to_string();
            db.conn().execute(
                "INSERT INTO extension_state (id, kind, enabled, data) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (id) DO UPDATE SET
                     kind = excluded.kind, enabled = excluded.enabled, data = excluded.data",
                params![id, kind.as_str(), enabled, data],
            )?;
            Ok(())
        })
    }

    /// Removes the row of the package `id`, if there is one: only for a
    /// package deleted through the service.
    pub(crate) fn forget_extension_state(&self, id: &str) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM extension_state WHERE id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn db() -> Database {
        Database::open_in_memory().unwrap()
    }

    /// A row as a later kind may write it, with data of its own.
    fn put_row(db: &Database, id: &str, kind: &str, enabled: bool, data: &str) {
        db.conn()
            .execute(
                "INSERT INTO extension_state (id, kind, enabled, data) VALUES (?1, ?2, ?3, ?4)",
                params![id, kind, enabled, data],
            )
            .unwrap();
    }

    #[test]
    fn without_a_row_a_layout_is_on_and_a_plugin_off() {
        let db = db();
        assert!(db.extension_states().unwrap().is_empty());
        assert_eq!(db.extension_state("club-tv").unwrap(), None);
        assert!(db.extension_enabled("club-tv", Kind::Layout).unwrap());
        assert!(!db.extension_enabled("wind", Kind::Plugin).unwrap());
        let states = db.extension_states().unwrap();
        assert!(states.is_enabled("club-tv", Kind::Layout));
        assert!(!states.is_enabled("wind", Kind::Plugin));
    }

    #[test]
    fn a_package_is_switched_off_and_on_again() {
        let db = db();
        db.set_extension_enabled("club-tv", Kind::Layout, false)
            .unwrap();
        assert!(!db.extension_enabled("club-tv", Kind::Layout).unwrap());
        assert_eq!(
            db.extension_state("club-tv").unwrap(),
            Some(ExtensionState {
                id: "club-tv".into(),
                kind: Kind::Layout,
                enabled: false,
                data: Map::new(),
            })
        );
        db.set_extension_enabled("club-tv", Kind::Layout, true)
            .unwrap();
        assert!(db.extension_enabled("club-tv", Kind::Layout).unwrap());
        let states = db.extension_states().unwrap();
        assert_eq!(states.len(), 1);
        assert!(states.is_enabled("club-tv", Kind::Layout));
        assert!(states.is_enabled("other", Kind::Layout));
    }

    #[test]
    fn switching_keeps_the_data_of_the_kind() {
        let db = db();
        put_row(&db, "wind", "plugin", true, r#"{"settings":{"host":"a"}}"#);
        db.set_extension_enabled("wind", Kind::Plugin, false)
            .unwrap();
        let state = db.extension_state("wind").unwrap().unwrap();
        assert!(!state.enabled);
        assert_eq!(
            Value::Object(state.data),
            json!({"settings": {"host": "a"}})
        );
    }

    #[test]
    fn a_row_of_another_kind_has_no_effect_and_is_replaced_whole() {
        let db = db();
        put_row(&db, "club", "plugin", true, r#"{"secrets":{"key":"x"}}"#);
        let states = db.extension_states().unwrap();
        assert!(states.is_enabled("club", Kind::Plugin));
        assert_eq!(states.of("club", Kind::Layout), None);
        // A layout of the same id is as a layout starts, whatever the row
        // says.
        put_row(&db, "other", "layout", false, "{}");
        assert!(!db.extension_enabled("other", Kind::Layout).unwrap());
        assert!(!db.extension_enabled("other", Kind::Plugin).unwrap());
        assert!(db.extension_enabled("club", Kind::Layout).unwrap());

        db.set_extension_enabled("club", Kind::Layout, false)
            .unwrap();
        let state = db.extension_state("club").unwrap().unwrap();
        assert_eq!((state.kind, state.enabled), (Kind::Layout, false));
        assert!(state.data.is_empty(), "the plugin's data went");
    }

    #[test]
    fn forgetting_removes_only_that_row() {
        let db = db();
        db.set_extension_enabled("a", Kind::Layout, false).unwrap();
        db.set_extension_enabled("b", Kind::Layout, false).unwrap();
        db.forget_extension_state("a").unwrap();
        db.forget_extension_state("nobody").unwrap();
        let ids: Vec<_> = db
            .extension_states()
            .unwrap()
            .iter()
            .map(|state| state.id.clone())
            .collect();
        assert_eq!(ids, ["b"]);
        assert!(db.extension_enabled("a", Kind::Layout).unwrap());
    }

    #[test]
    fn data_is_put_by_its_key_keeping_the_rest() {
        let db = db();
        // A new row is as its kind starts.
        db.put_extension_data("wind", Kind::Plugin, "settings", json!({"club": "SRC"}))
            .unwrap();
        let state = db.extension_state("wind").unwrap().unwrap();
        assert!(!state.enabled);
        assert_eq!(
            Value::Object(state.data),
            json!({"settings": {"club": "SRC"}})
        );
        // Whether it is on and the other data stay.
        db.set_extension_enabled("wind", Kind::Plugin, true)
            .unwrap();
        db.put_extension_data("wind", Kind::Plugin, "later", json!(1))
            .unwrap();
        db.put_extension_data("wind", Kind::Plugin, "settings", json!({}))
            .unwrap();
        let states = db.extension_states().unwrap();
        assert!(states.is_enabled("wind", Kind::Plugin));
        assert_eq!(
            states.data_of("wind", Kind::Plugin, "settings"),
            Some(&json!({}))
        );
        assert_eq!(
            states.data_of("wind", Kind::Plugin, "later"),
            Some(&json!(1))
        );
        assert_eq!(states.data_of("wind", Kind::Layout, "later"), None);
        // A row of another kind is replaced whole.
        db.put_extension_data("wind", Kind::Layout, "other", json!(true))
            .unwrap();
        let state = db.extension_state("wind").unwrap().unwrap();
        assert_eq!((state.kind, state.enabled), (Kind::Layout, true));
        assert_eq!(Value::Object(state.data), json!({"other": true}));
    }

    #[test]
    fn unreadable_data_counts_as_none() {
        let db = db();
        put_row(&db, "wind", "plugin", false, "not json");
        put_row(&db, "rain", "plugin", false, "[1]");
        for id in ["wind", "rain"] {
            assert!(db.extension_state(id).unwrap().unwrap().data.is_empty());
        }
    }
}
