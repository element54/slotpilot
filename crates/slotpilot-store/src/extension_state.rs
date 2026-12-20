//! What the service keeps of the extension packages beside their files,
//! in the database (`extension_state`), a row each:
//!
//! - **of a part** (by its id `<package>/<part>` and its kind): whether
//!   it is on, and what else its kind needs (`data`, a JSON object, `{}`
//!   until a kind uses it; a plugin's settings). A part without a row is
//!   on; a plugin runs only once its package's plugins are approved too,
//!   and only if it is one of the plugins approved.
//!   A row belongs to a part by its id and kind; one of another kind has
//!   no effect on it, and is replaced once the part is switched.
//! - **of a package** (by its id, of the kind `package`,
//!   [`PackageState`]): whether its plugins are approved (`enabled`), the
//!   plugins approved with the rights each asked for then
//!   (`data.approved_plugins`, [`ApprovedPlugins`]), and whether an editor
//!   made it (`data.own`). A package without a row is neither. An approval
//!   kept by an older version names no plugins; it counts for the package
//!   as it is when it is next replaced ([`crate::Extensions::upload`]).
//!
//! The rows are removed only when their package is deleted through the
//! service ([`crate::Extensions::delete`]), or a part's when the part is
//! removed from its package ([`crate::Extensions::remove_part`]), never by
//! themselves: a folder that cannot be read for a moment, or a package
//! removed by hand, must not lose what was kept of it. A row without a package has no effect
//! while there is none, and holds again for a package or part of its id
//! and kind that comes back. Being in the database, the rows are in every
//! backup and come back with it.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{OptionalExtension, Row, params};
use serde_json::{Map, Value};

use crate::db::{Database, DbError};
use crate::extensions::{Kind, split_part_id};
use crate::plugin_file::PluginRights;

/// The kind of the row of a package.
const PACKAGE: &str = "package";

/// The key of `data` that marks a package an editor made.
const OWN: &str = "own";

/// The key of `data` that holds the plugins approved.
const APPROVED_PLUGINS: &str = "approved_plugins";

/// The plugins of a package an administrator approved, by their ids within
/// the package, each with the rights it asked for then.
pub type ApprovedPlugins = BTreeMap<String, PluginRights>;

/// What is kept of one part.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionState {
    /// The part's id, `<package>/<part>`.
    pub id: String,
    /// The kind of the part the row was written for.
    pub kind: Kind,
    pub enabled: bool,
    /// What else its kind keeps; an empty object if nothing.
    pub data: Map<String, Value>,
}

/// What is kept of one package.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PackageState {
    /// Whether its plugins are approved: an administrator confirmed that
    /// their code may run in the browsers of the displays.
    pub approved: bool,
    /// Whether an editor made it, so that its part may be changed; one
    /// uploaded is not (its parts can only be copied).
    pub own: bool,
}

/// The rows of all parts and packages ([`Database::extension_states`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExtensionStates {
    parts: BTreeMap<String, ExtensionState>,
    packages: BTreeMap<String, PackageState>,
    /// The ids within their package of the plugins approved, of packages
    /// whose approval names them.
    approved_plugins: BTreeMap<String, BTreeSet<String>>,
}

impl ExtensionStates {
    /// The row of the part `id`, of whatever kind.
    pub fn get(&self, id: &str) -> Option<&ExtensionState> {
        self.parts.get(id)
    }

    /// The row of the part `id` if it was written for a part of `kind`.
    pub fn of(&self, id: &str, kind: Kind) -> Option<&ExtensionState> {
        self.get(id).filter(|state| state.kind == kind)
    }

    /// Whether the part `id` of the kind `kind` is on: as its row says, on
    /// without one.
    pub fn is_enabled(&self, id: &str, kind: Kind) -> bool {
        self.of(id, kind).is_none_or(|state| state.enabled)
    }

    /// What is kept of the package `id`; nothing without a row.
    pub fn package(&self, id: &str) -> PackageState {
        self.packages.get(id).copied().unwrap_or_default()
    }

    /// Whether the plugin `id` (`<package>/<part>`) is approved: its
    /// package's plugins are approved, and it is one of those approved (or
    /// the approval, kept by an older version, names none).
    pub fn plugin_approved(&self, id: &str) -> bool {
        split_part_id(id).is_some_and(|(package, part)| {
            self.package(package).approved
                && self
                    .approved_plugins
                    .get(package)
                    .is_none_or(|approved| approved.contains(part))
        })
    }

    /// Whether the plugin `id` (`<package>/<part>`) runs: it is on and
    /// approved ([`plugin_approved`](Self::plugin_approved)).
    pub fn plugin_runs(&self, id: &str) -> bool {
        self.plugin_approved(id) && self.is_enabled(id, Kind::Plugin)
    }

    /// The value under `key` in the data of the row of `id` if it was
    /// written for a part of `kind`.
    pub fn data_of(&self, id: &str, kind: Kind, key: &str) -> Option<&Value> {
        self.of(id, kind)?.data.get(key)
    }

    /// Every row of a part, by id.
    pub fn iter(&self) -> impl Iterator<Item = &ExtensionState> {
        self.parts.values()
    }

    /// The rows of parts.
    pub fn len(&self) -> usize {
        self.parts.len()
    }

    /// Whether there is no row at all.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.packages.is_empty()
    }
}

/// A row as read: of a part, of a package, or of a kind this version does
/// not know (which it cannot have written).
enum Read {
    Part(ExtensionState),
    /// With the ids of the plugins approved, if the approval names them.
    Package(String, PackageState, Option<BTreeSet<String>>),
    Unknown,
}

/// The data kept as `data`; unreadable data counts as none.
fn data_of(data: &str) -> Map<String, Value> {
    match serde_json::from_str(data) {
        Ok(Value::Object(data)) => data,
        _ => Map::new(),
    }
}

fn read_row(row: &Row<'_>) -> rusqlite::Result<Read> {
    let id: String = row.get(0)?;
    let kind: String = row.get(1)?;
    let enabled: bool = row.get(2)?;
    let data = data_of(&row.get::<_, String>(3)?);
    if kind == PACKAGE {
        let own = data.get(OWN).and_then(Value::as_bool).unwrap_or(false);
        let approved = match data.get(APPROVED_PLUGINS) {
            Some(Value::Object(plugins)) => Some(plugins.keys().cloned().collect()),
            _ => None,
        };
        return Ok(Read::Package(
            id,
            PackageState {
                approved: enabled,
                own,
            },
            approved,
        ));
    }
    let Some(kind) = Kind::parse(&kind) else {
        return Ok(Read::Unknown);
    };
    Ok(Read::Part(ExtensionState {
        id,
        kind,
        enabled,
        data,
    }))
}

impl Database {
    /// The rows of all parts and packages, also of those not there.
    pub fn extension_states(&self) -> Result<ExtensionStates, DbError> {
        let mut states = ExtensionStates::default();
        let rows = self
            .conn()
            .prepare("SELECT id, kind, enabled, data FROM extension_state")?
            .query_map([], read_row)?
            .collect::<Result<Vec<_>, _>>()?;
        for row in rows {
            match row {
                Read::Part(state) => {
                    states.parts.insert(state.id.clone(), state);
                }
                Read::Package(id, state, approved) => {
                    if let Some(approved) = approved {
                        states.approved_plugins.insert(id.clone(), approved);
                    }
                    states.packages.insert(id, state);
                }
                Read::Unknown => {}
            }
        }
        Ok(states)
    }

    fn row(&self, id: &str) -> Result<Option<Read>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT id, kind, enabled, data FROM extension_state WHERE id = ?1",
                [id],
                read_row,
            )
            .optional()?)
    }

    /// The row of the part `id`, of whatever kind; `None` if there is
    /// none.
    pub fn extension_state(&self, id: &str) -> Result<Option<ExtensionState>, DbError> {
        Ok(match self.row(id)? {
            Some(Read::Part(state)) => Some(state),
            _ => None,
        })
    }

    /// What is kept of the package `id` ([`ExtensionStates::package`]).
    pub fn package_state(&self, id: &str) -> Result<PackageState, DbError> {
        Ok(match self.row(id)? {
            Some(Read::Package(_, state, _)) => state,
            _ => PackageState::default(),
        })
    }

    /// Whether the part `id` of the kind `kind` is on
    /// ([`ExtensionStates::is_enabled`]).
    pub fn extension_enabled(&self, id: &str, kind: Kind) -> Result<bool, DbError> {
        let state = self.extension_state(id)?;
        Ok(state
            .filter(|state| state.kind == kind)
            .is_none_or(|state| state.enabled))
    }

    /// Whether the plugin `id` runs ([`ExtensionStates::plugin_runs`]).
    pub fn plugin_runs(&self, id: &str) -> Result<bool, DbError> {
        let Some((package, part)) = split_part_id(id) else {
            return Ok(false);
        };
        if !self.package_state(package)?.approved {
            return Ok(false);
        }
        let approved = match self.approved_plugins(package)? {
            Some(approved) => approved.contains_key(part),
            None => true,
        };
        Ok(approved && self.extension_enabled(id, Kind::Plugin)?)
    }

    /// Keeps that the part `id` of the kind `kind` is on or off. Its data
    /// stays; a row written for another kind is replaced, its data with
    /// it. Whether the part is there and may be switched is the caller's
    /// affair ([`crate::Extensions::set_enabled`]).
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

    /// The data of the row of the package `id`; empty without one.
    fn package_data(&self, id: &str) -> Result<Map<String, Value>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT data FROM extension_state WHERE id = ?1 AND kind = ?2",
                params![id, PACKAGE],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .map(|data| data_of(&data))
            .unwrap_or_default())
    }

    /// Writes what is kept of the package `id`, with `data`.
    fn put_package_state(
        &self,
        id: &str,
        state: PackageState,
        mut data: Map<String, Value>,
    ) -> Result<(), DbError> {
        data.insert(OWN.to_owned(), Value::Bool(state.own));
        self.conn().execute(
            "INSERT INTO extension_state (id, kind, enabled, data) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET
                 kind = excluded.kind, enabled = excluded.enabled, data = excluded.data",
            params![id, PACKAGE, state.approved, Value::Object(data).to_string()],
        )?;
        Ok(())
    }

    /// The plugins approved of the package `id`, with the rights each
    /// asked for then; `None` if its plugins are not approved, or approved
    /// by an older version that kept no plugins (or kept them
    /// unreadably).
    pub fn approved_plugins(&self, id: &str) -> Result<Option<ApprovedPlugins>, DbError> {
        if !self.package_state(id)?.approved {
            return Ok(None);
        }
        let data = self.package_data(id)?;
        let Some(Value::Object(plugins)) = data.get(APPROVED_PLUGINS) else {
            return Ok(None);
        };
        Ok(Some(
            plugins
                .iter()
                .map(|(part, rights)| (part.clone(), PluginRights::peek(rights)))
                .collect(),
        ))
    }

    /// Approves the plugins `approved` of the package `id`, keeping the
    /// rights each asks for, or takes the approval back (`None`). Whether
    /// the package is there and holds plugins is the caller's affair
    /// ([`crate::Extensions::set_plugins_approved`]).
    pub(crate) fn set_plugins_approved(
        &self,
        id: &str,
        approved: Option<&ApprovedPlugins>,
    ) -> Result<(), DbError> {
        self.atomically(|db| {
            let state = db.package_state(id)?;
            let mut data = db.package_data(id)?;
            match approved {
                Some(plugins) => {
                    let plugins = serde_json::to_value(plugins).expect("rights are JSON");
                    data.insert(APPROVED_PLUGINS.to_owned(), plugins);
                }
                None => {
                    data.remove(APPROVED_PLUGINS);
                }
            }
            let state = PackageState {
                approved: approved.is_some(),
                ..state
            };
            db.put_package_state(id, state, data)
        })
    }

    /// Keeps whether an editor made the package `id`; a package that is
    /// neither approved nor own keeps no row.
    pub(crate) fn set_package_own(&self, id: &str, own: bool) -> Result<(), DbError> {
        self.atomically(|db| {
            let state = db.package_state(id)?;
            if state.own == own {
                return Ok(());
            }
            let data = db.package_data(id)?;
            db.put_package_state(id, PackageState { own, ..state }, data)
        })
    }

    /// Keeps `value` under `key` in the data of the part `id` of the kind
    /// `kind`, the rest of its data and whether it is on as they are. A
    /// part without a row gets one, on; a row written for another kind is
    /// replaced, its data with it. Whether the part is there and what its
    /// kind keeps is the caller's affair.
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
                _ => (true, Map::new()),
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

    /// Removes the row of the part `id` (`<package>/<part>`), if there is
    /// one: only for a part removed from its package through the service.
    pub(crate) fn forget_part_state(&self, id: &str) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM extension_state WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Removes the rows of the package `id` and of its parts, if there
    /// are any: only for a package deleted through the service.
    pub(crate) fn forget_extension_state(&self, id: &str) -> Result<(), DbError> {
        self.conn().execute(
            "DELETE FROM extension_state
             WHERE id = ?1 OR substr(id, 1, length(?1) + 1) = ?1 || '/'",
            [id],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::plugin_file::Role;

    fn db() -> Database {
        Database::open_in_memory().unwrap()
    }

    /// Approves the plugins of the package `id`, a plugin `wind` that
    /// reads.
    fn approve(db: &Database, id: &str) {
        let plugins = ApprovedPlugins::from([("wind".to_owned(), PluginRights::default())]);
        db.set_plugins_approved(id, Some(&plugins)).unwrap();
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
    fn without_a_row_a_part_is_on_and_a_package_neither_approved_nor_own() {
        let db = db();
        assert!(db.extension_states().unwrap().is_empty());
        assert_eq!(db.extension_state("club/tv").unwrap(), None);
        assert!(db.extension_enabled("club/tv", Kind::Layout).unwrap());
        assert!(db.extension_enabled("club/wind", Kind::Plugin).unwrap());
        assert_eq!(db.package_state("club").unwrap(), PackageState::default());
        assert!(!db.plugin_runs("club/wind").unwrap());
        let states = db.extension_states().unwrap();
        assert!(states.is_enabled("club/tv", Kind::Layout));
        assert!(states.is_enabled("club/wind", Kind::Plugin));
        assert!(!states.plugin_runs("club/wind"));
    }

    #[test]
    fn a_part_is_switched_off_and_on_again() {
        let db = db();
        db.set_extension_enabled("club/tv", Kind::Layout, false)
            .unwrap();
        assert!(!db.extension_enabled("club/tv", Kind::Layout).unwrap());
        assert_eq!(
            db.extension_state("club/tv").unwrap(),
            Some(ExtensionState {
                id: "club/tv".into(),
                kind: Kind::Layout,
                enabled: false,
                data: Map::new(),
            })
        );
        db.set_extension_enabled("club/tv", Kind::Layout, true)
            .unwrap();
        assert!(db.extension_enabled("club/tv", Kind::Layout).unwrap());
        let states = db.extension_states().unwrap();
        assert_eq!(states.len(), 1);
        assert!(states.is_enabled("club/tv", Kind::Layout));
        assert!(states.is_enabled("club/other", Kind::Layout));
    }

    #[test]
    fn a_plugin_runs_while_it_is_on_and_its_package_approved() {
        let db = db();
        let plugins = ApprovedPlugins::from(
            ["wind", "rain"].map(|part| (part.to_owned(), PluginRights::default())),
        );
        db.set_plugins_approved("club", Some(&plugins)).unwrap();
        assert!(db.plugin_runs("club/wind").unwrap());
        // Only the plugins approved.
        assert!(!db.plugin_runs("club/sun").unwrap());
        assert!(!db.extension_states().unwrap().plugin_runs("club/sun"));
        assert!(db.extension_states().unwrap().plugin_runs("club/rain"));
        db.set_extension_enabled("club/wind", Kind::Plugin, false)
            .unwrap();
        assert!(!db.plugin_runs("club/wind").unwrap());
        assert!(db.plugin_runs("club/rain").unwrap());
        // Another package's approval is its own.
        assert!(!db.plugin_runs("other/wind").unwrap());
        db.set_plugins_approved("club", None).unwrap();
        let states = db.extension_states().unwrap();
        assert!(!states.plugin_runs("club/rain"));
        assert_eq!(states.package("club"), PackageState::default());
        // Not a part's id.
        assert!(!states.plugin_runs("club"));
    }

    #[test]
    fn approval_and_own_are_kept_apart() {
        let db = db();
        db.set_package_own("club", true).unwrap();
        approve(&db, "club");
        assert_eq!(
            db.package_state("club").unwrap(),
            PackageState {
                approved: true,
                own: true
            }
        );
        db.set_package_own("club", false).unwrap();
        assert_eq!(
            db.extension_states().unwrap().package("club"),
            PackageState {
                approved: true,
                own: false
            }
        );
        // Taking back what is not there writes nothing.
        db.set_package_own("other", false).unwrap();
        assert!(db.extension_states().unwrap().package("other") == PackageState::default());
        assert_eq!(
            db.conn()
                .query_row(
                    "SELECT COUNT(*) FROM extension_state WHERE id = 'other'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }

    #[test]
    fn rows_of_parts_and_of_packages_do_not_meet() {
        let db = db();
        approve(&db, "club");
        assert_eq!(db.extension_state("club").unwrap(), None);
        let states = db.extension_states().unwrap();
        assert_eq!(states.len(), 0);
        assert_eq!(states.get("club"), None);
        db.set_extension_enabled("club/tv", Kind::Layout, false)
            .unwrap();
        assert_eq!(
            db.package_state("club/tv").unwrap(),
            PackageState::default()
        );
        assert!(db.package_state("club").unwrap().approved);
    }

    #[test]
    fn switching_keeps_the_data_of_the_kind() {
        let db = db();
        put_row(
            &db,
            "club/wind",
            "plugin",
            true,
            r#"{"settings":{"host":"a"}}"#,
        );
        db.set_extension_enabled("club/wind", Kind::Plugin, false)
            .unwrap();
        let state = db.extension_state("club/wind").unwrap().unwrap();
        assert!(!state.enabled);
        assert_eq!(
            Value::Object(state.data),
            json!({"settings": {"host": "a"}})
        );
    }

    #[test]
    fn a_row_of_another_kind_has_no_effect_and_is_replaced_whole() {
        let db = db();
        put_row(&db, "club/a", "plugin", false, r#"{"secrets":{"key":"x"}}"#);
        let states = db.extension_states().unwrap();
        assert!(!states.is_enabled("club/a", Kind::Plugin));
        assert_eq!(states.of("club/a", Kind::Layout), None);
        // A layout of the same id is as a layout starts, whatever the row
        // says.
        assert!(db.extension_enabled("club/a", Kind::Layout).unwrap());

        db.set_extension_enabled("club/a", Kind::Layout, false)
            .unwrap();
        let state = db.extension_state("club/a").unwrap().unwrap();
        assert_eq!((state.kind, state.enabled), (Kind::Layout, false));
        assert!(state.data.is_empty(), "the plugin's data went");
    }

    #[test]
    fn a_row_of_a_kind_not_known_is_passed_over() {
        let db = db();
        put_row(&db, "club/sound", "sound", true, "{}");
        let states = db.extension_states().unwrap();
        assert!(states.is_empty());
        assert_eq!(db.extension_state("club/sound").unwrap(), None);
    }

    #[test]
    fn forgetting_removes_the_rows_of_the_package_and_its_parts_only() {
        let db = db();
        approve(&db, "a");
        db.set_extension_enabled("a/tv", Kind::Layout, false)
            .unwrap();
        db.set_extension_enabled("a/wind", Kind::Plugin, false)
            .unwrap();
        db.set_extension_enabled("ab/tv", Kind::Layout, false)
            .unwrap();
        approve(&db, "ab");
        db.forget_extension_state("a").unwrap();
        db.forget_extension_state("nobody").unwrap();
        let states = db.extension_states().unwrap();
        let ids: Vec<_> = states.iter().map(|state| state.id.clone()).collect();
        assert_eq!(ids, ["ab/tv"]);
        assert!(states.package("ab").approved);
        assert!(!states.package("a").approved);
        assert!(db.extension_enabled("a/tv", Kind::Layout).unwrap());
    }

    #[test]
    fn data_is_put_by_its_key_keeping_the_rest() {
        let db = db();
        // A new row is on.
        db.put_extension_data(
            "club/wind",
            Kind::Plugin,
            "settings",
            json!({"club": "SRC"}),
        )
        .unwrap();
        let state = db.extension_state("club/wind").unwrap().unwrap();
        assert!(state.enabled);
        assert_eq!(
            Value::Object(state.data),
            json!({"settings": {"club": "SRC"}})
        );
        // Whether it is on and the other data stay.
        db.set_extension_enabled("club/wind", Kind::Plugin, false)
            .unwrap();
        db.put_extension_data("club/wind", Kind::Plugin, "later", json!(1))
            .unwrap();
        db.put_extension_data("club/wind", Kind::Plugin, "settings", json!({}))
            .unwrap();
        let states = db.extension_states().unwrap();
        assert!(!states.is_enabled("club/wind", Kind::Plugin));
        assert_eq!(
            states.data_of("club/wind", Kind::Plugin, "settings"),
            Some(&json!({}))
        );
        assert_eq!(
            states.data_of("club/wind", Kind::Plugin, "later"),
            Some(&json!(1))
        );
        assert_eq!(states.data_of("club/wind", Kind::Layout, "later"), None);
        // A row of another kind is replaced whole.
        db.put_extension_data("club/wind", Kind::Layout, "other", json!(true))
            .unwrap();
        let state = db.extension_state("club/wind").unwrap().unwrap();
        assert_eq!((state.kind, state.enabled), (Kind::Layout, true));
        assert_eq!(Value::Object(state.data), json!({"other": true}));
    }

    #[test]
    fn unreadable_data_counts_as_none() {
        let db = db();
        put_row(&db, "club/wind", "plugin", false, "not json");
        put_row(&db, "club/rain", "plugin", false, "[1]");
        put_row(&db, "club", "package", true, "not json");
        for id in ["club/wind", "club/rain"] {
            assert!(db.extension_state(id).unwrap().unwrap().data.is_empty());
        }
        assert_eq!(
            db.package_state("club").unwrap(),
            PackageState {
                approved: true,
                own: false
            }
        );
    }

    #[test]
    fn an_approval_keeps_what_was_approved_and_taking_it_back_forgets_it() {
        let db = db();
        db.set_package_own("club", true).unwrap();
        assert_eq!(db.approved_plugins("club").unwrap(), None);
        let plugins = ApprovedPlugins::from([
            ("wind".to_owned(), PluginRights::default()),
            (
                "lamp".to_owned(),
                PluginRights {
                    role: Role::RaceControl,
                    http: vec!["http://{lamp}/state".into()],
                },
            ),
        ]);
        db.set_plugins_approved("club", Some(&plugins)).unwrap();
        assert_eq!(db.approved_plugins("club").unwrap(), Some(plugins.clone()));
        assert_eq!(
            db.package_state("club").unwrap(),
            PackageState {
                approved: true,
                own: true
            }
        );
        let data: String = db
            .conn()
            .query_row(
                "SELECT data FROM extension_state WHERE id = 'club'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&data).unwrap(),
            json!({
                "own": true,
                "approved_plugins": {
                    "lamp": {"role": "race_control", "http": ["http://{lamp}/state"]},
                    "wind": {"role": "read", "http": []}
                }
            })
        );
        // Being own again keeps them.
        db.set_package_own("club", false).unwrap();
        assert_eq!(db.approved_plugins("club").unwrap(), Some(plugins));
        db.set_plugins_approved("club", None).unwrap();
        assert_eq!(db.approved_plugins("club").unwrap(), None);
        assert!(!db.package_state("club").unwrap().approved);
    }

    #[test]
    fn an_approval_kept_before_names_no_plugins() {
        let db = db();
        // As an older version kept an approval.
        put_row(&db, "club", "package", true, r#"{"own":false}"#);
        assert!(db.package_state("club").unwrap().approved);
        assert_eq!(db.approved_plugins("club").unwrap(), None);
        // Unreadable ones count as none; a role not known as the most.
        put_row(&db, "other", "package", true, r#"{"approved_plugins":[1]}"#);
        assert_eq!(db.approved_plugins("other").unwrap(), None);
        put_row(
            &db,
            "third",
            "package",
            true,
            r#"{"approved_plugins":{"wind":{"role":"boss"}}}"#,
        );
        assert_eq!(
            db.approved_plugins("third").unwrap(),
            Some(ApprovedPlugins::from([(
                "wind".to_owned(),
                PluginRights {
                    role: Role::Admin,
                    http: vec![]
                }
            )]))
        );
        // Not approved: none.
        put_row(
            &db,
            "fourth",
            "package",
            false,
            r#"{"approved_plugins":{"wind":{}}}"#,
        );
        assert_eq!(db.approved_plugins("fourth").unwrap(), None);
    }
}
