//! Presets of race views: a named set of view settings (lanes, design,
//! theme, language, sound) that any display opens by link or QR code, and
//! whether the preset shows in the menu of the app.
//!
//! The settings belong to the browser UI. They are kept as a JSON object
//! that the store does not interpret, so the UI can add settings later
//! without a new migration.

use rusqlite::{OptionalExtension, Row, params};
use serde_json::{Map, Value};

use crate::db::{Database, DbError};
use crate::profile_dir::name_slug;
use crate::record::{Invalid, RecordError, required_name};

/// The largest settings object accepted, as JSON text in bytes.
pub const MAX_PRESET_SETTINGS_BYTES: usize = 8 * 1024;

/// The longest preset name accepted, in characters.
pub const MAX_PRESET_NAME_CHARS: usize = 60;

/// The slug of a preset whose name has no letters or digits.
const FALLBACK_SLUG: &str = "preset";

/// A saved preset. The slug is made from the first name and stays when the
/// preset is renamed, so links and QR codes keep working.
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub slug: String,
    pub name: String,
    pub settings: Map<String, Value>,
    /// Whether the menu of the app lists the preset under the displays;
    /// a new preset does not.
    pub in_menu: bool,
}

/// What the user enters to create or change a preset.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PresetInput {
    pub name: String,
    pub settings: Map<String, Value>,
}

impl PresetInput {
    /// The name as it is saved and the settings as JSON text, or the first
    /// rule the input breaks.
    fn checked(&self) -> Result<(String, String), Invalid> {
        let name = required_name(&self.name)?;
        if name.chars().count() > MAX_PRESET_NAME_CHARS {
            return Err(Invalid::NameTooLong);
        }
        let settings = Value::Object(self.settings.clone()).to_string();
        if settings.len() > MAX_PRESET_SETTINGS_BYTES {
            return Err(Invalid::PresetSettings);
        }
        Ok((name, settings))
    }
}

const COLUMNS: &str = "slug, name, settings, in_menu";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Preset> {
    let text: String = row.get(2)?;
    // Written by this module, so always an object; anything else counts as
    // no settings rather than making the preset unreadable.
    let settings = match serde_json::from_str(&text) {
        Ok(Value::Object(settings)) => settings,
        _ => Map::new(),
    };
    Ok(Preset {
        slug: row.get(0)?,
        name: row.get(1)?,
        settings,
        in_menu: row.get(3)?,
    })
}

impl Database {
    /// Saves a new preset under a slug made from its name, with a number
    /// added if the slug is taken.
    pub fn create_preset(&self, input: &PresetInput) -> Result<Preset, RecordError> {
        let (name, settings) = input.checked()?;
        let base = match name_slug(&name) {
            slug if slug.is_empty() => FALLBACK_SLUG.to_owned(),
            slug => slug,
        };
        let slug = self.atomically(|db| -> Result<String, DbError> {
            let taken = |slug: &str| -> rusqlite::Result<bool> {
                db.conn()
                    .query_row("SELECT 1 FROM view_presets WHERE slug = ?1", [slug], |_| {
                        Ok(())
                    })
                    .optional()
                    .map(|found| found.is_some())
            };
            let mut slug = base.clone();
            let mut number = 2;
            while taken(&slug)? {
                slug = format!("{base}-{number}");
                number += 1;
            }
            db.conn().execute(
                "INSERT INTO view_presets (slug, name, settings) VALUES (?1, ?2, ?3)",
                params![slug, name, settings],
            )?;
            Ok(slug)
        })?;
        Ok(Preset {
            slug,
            name,
            settings: input.settings.clone(),
            in_menu: false,
        })
    }

    pub fn preset(&self, slug: &str) -> Result<Option<Preset>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM view_presets WHERE slug = ?1"),
                [slug],
                from_row,
            )
            .optional()?)
    }

    /// All presets, sorted by name, ignoring case.
    pub fn presets(&self) -> Result<Vec<Preset>, DbError> {
        let mut statement = self
            .conn()
            .prepare(&format!("SELECT {COLUMNS} FROM view_presets"))?;
        let mut presets = statement
            .query_map([], from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        presets.sort_by_cached_key(|preset| (preset.name.to_lowercase(), preset.slug.clone()));
        Ok(presets)
    }

    /// Replaces the name and settings of a preset; the slug and whether
    /// it shows in the menu stay.
    pub fn update_preset(&self, slug: &str, input: &PresetInput) -> Result<Preset, RecordError> {
        let (name, settings) = input.checked()?;
        let in_menu = self
            .conn()
            .query_row(
                "UPDATE view_presets SET name = ?2, settings = ?3 WHERE slug = ?1 \
                 RETURNING in_menu",
                params![slug, name, settings],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(RecordError::NotFound)?;
        Ok(Preset {
            slug: slug.to_owned(),
            name,
            settings: input.settings.clone(),
            in_menu,
        })
    }

    /// Lists the preset in the menu of the app under the displays, or not.
    pub fn set_preset_in_menu(&self, slug: &str, in_menu: bool) -> Result<(), RecordError> {
        if self.conn().execute(
            "UPDATE view_presets SET in_menu = ?2 WHERE slug = ?1",
            params![slug, in_menu],
        )? == 0
        {
            return Err(RecordError::NotFound);
        }
        Ok(())
    }

    pub fn delete_preset(&self, slug: &str) -> Result<(), RecordError> {
        if self
            .conn()
            .execute("DELETE FROM view_presets WHERE slug = ?1", [slug])?
            == 0
        {
            return Err(RecordError::NotFound);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn input(name: &str, settings: Value) -> PresetInput {
        PresetInput {
            name: name.to_owned(),
            settings: match settings {
                Value::Object(map) => map,
                other => panic!("not an object: {other}"),
            },
        }
    }

    fn invalid(result: Result<Preset, RecordError>) -> Invalid {
        match result {
            Err(RecordError::Invalid(invalid)) => invalid,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn a_created_preset_can_be_read_back() {
        let db = Database::open_in_memory().unwrap();
        let settings = json!({"design": "tv", "lanes": [0, 1], "sound": {"voice": null}});
        let created = db
            .create_preset(&input("  TV Wohnzimmer ", settings.clone()))
            .unwrap();
        assert_eq!(created.slug, "tv-wohnzimmer");
        assert_eq!(created.name, "TV Wohnzimmer");
        assert_eq!(Value::Object(created.settings.clone()), settings);
        assert_eq!(db.preset("tv-wohnzimmer").unwrap(), Some(created));
    }

    #[test]
    fn unknown_settings_are_kept_as_they_are() {
        let db = Database::open_in_memory().unwrap();
        let settings = json!({"design": "gauges", "later": {"nested": [1, "two", null]}});
        let preset = db.create_preset(&input("Later", settings.clone())).unwrap();
        let read = db.preset(&preset.slug).unwrap().unwrap();
        assert_eq!(Value::Object(read.settings), settings);
    }

    #[test]
    fn slugs_are_made_unique_and_fall_back_for_names_without_letters() {
        let db = Database::open_in_memory().unwrap();
        let first = db.create_preset(&input("Tür & Tor", json!({}))).unwrap();
        let second = db.create_preset(&input("Tür/Tor", json!({}))).unwrap();
        let third = db.create_preset(&input("!!!", json!({}))).unwrap();
        assert_eq!(first.slug, "tuer-tor");
        assert_eq!(second.slug, "tuer-tor-2");
        assert_eq!(third.slug, "preset");
    }

    #[test]
    fn a_preset_needs_a_short_enough_name_and_small_settings() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(
            invalid(db.create_preset(&input(" ", json!({})))),
            Invalid::EmptyName
        );
        assert_eq!(
            invalid(db.create_preset(&input(&"x".repeat(61), json!({})))),
            Invalid::NameTooLong
        );
        let big = json!({"text": "x".repeat(MAX_PRESET_SETTINGS_BYTES)});
        assert_eq!(
            invalid(db.create_preset(&input("Big", big))),
            Invalid::PresetSettings
        );
        assert!(db.presets().unwrap().is_empty());
    }

    #[test]
    fn presets_are_listed_by_name_ignoring_case() {
        let db = Database::open_in_memory().unwrap();
        for name in ["tower", "Handy", "TV"] {
            db.create_preset(&input(name, json!({}))).unwrap();
        }
        let names: Vec<_> = db.presets().unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Handy", "tower", "TV"]);
    }

    #[test]
    fn an_update_keeps_the_slug() {
        let db = Database::open_in_memory().unwrap();
        let preset = db
            .create_preset(&input("TV", json!({"design": "tv"})))
            .unwrap();
        let updated = db
            .update_preset(
                &preset.slug,
                &input("Big screen", json!({"design": "tower"})),
            )
            .unwrap();
        assert_eq!(updated.slug, "tv");
        assert_eq!(updated.name, "Big screen");
        assert_eq!(db.preset("tv").unwrap(), Some(updated));
    }

    #[test]
    fn a_preset_shows_in_the_menu_only_when_asked_and_keeps_it() {
        let db = Database::open_in_memory().unwrap();
        let preset = db.create_preset(&input("TV", json!({}))).unwrap();
        assert!(!preset.in_menu);
        assert!(!db.preset("tv").unwrap().unwrap().in_menu);

        db.set_preset_in_menu("tv", true).unwrap();
        assert!(db.preset("tv").unwrap().unwrap().in_menu);
        assert!(db.presets().unwrap()[0].in_menu);

        let updated = db
            .update_preset("tv", &input("Big TV", json!({"design": "tower"})))
            .unwrap();
        assert!(updated.in_menu);
        assert!(db.preset("tv").unwrap().unwrap().in_menu);

        db.set_preset_in_menu("tv", false).unwrap();
        assert!(!db.preset("tv").unwrap().unwrap().in_menu);
    }

    #[test]
    fn missing_presets_are_not_found() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.preset("nope").unwrap(), None);
        let result = db.update_preset("nope", &input("X", json!({})));
        assert!(matches!(result, Err(RecordError::NotFound)), "{result:?}");
        assert!(matches!(
            db.delete_preset("nope"),
            Err(RecordError::NotFound)
        ));
        assert!(matches!(
            db.set_preset_in_menu("nope", true),
            Err(RecordError::NotFound)
        ));
    }

    #[test]
    fn a_deleted_preset_is_gone_and_its_slug_free_again() {
        let db = Database::open_in_memory().unwrap();
        let preset = db.create_preset(&input("TV", json!({}))).unwrap();
        db.delete_preset(&preset.slug).unwrap();
        assert_eq!(db.preset("tv").unwrap(), None);
        assert_eq!(
            db.create_preset(&input("TV", json!({}))).unwrap().slug,
            "tv"
        );
    }
}
