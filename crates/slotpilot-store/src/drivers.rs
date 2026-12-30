//! Drivers: created once, then put on a lane for any race.

use std::time::SystemTime;

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Deserializer};

use crate::birth_date::BirthDate;
use crate::db::{Database, DbError};
use crate::photos::Photos;
use crate::record::{Invalid, RecordError, optional_text, short_name};

/// A driver's id, assigned by the database. Ids of deleted drivers are not
/// reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DriverId(pub i64);

/// A driver's name: a first name and maybe a last name, each without outer
/// spaces and with single spaces between words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriverName {
    pub first: String,
    pub last: Option<String>,
}

impl DriverName {
    pub fn new(first: &str, last: Option<&str>) -> Self {
        DriverName {
            first: single_spaced(first),
            last: last.map(single_spaced).filter(|last| !last.is_empty()),
        }
    }

    /// The name out of one text, as earlier versions kept it: the last of
    /// several words is the last name, a single word the first name.
    pub fn split(name: &str) -> Self {
        let words: Vec<&str> = name.split_whitespace().collect();
        match words.as_slice() {
            [first @ .., last] if !first.is_empty() => DriverName {
                first: first.join(" "),
                last: Some((*last).to_owned()),
            },
            words => DriverName {
                first: words.join(" "),
                last: None,
            },
        }
    }

    /// The name on one line: "First Last".
    pub fn full(&self) -> String {
        match &self.last {
            Some(last) => format!("{} {last}", self.first),
            None => self.first.clone(),
        }
    }
}

/// `text` without outer spaces, its words one space apart.
fn single_spaced(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A saved driver. The photo is a file kept by [`Photos`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Driver {
    pub id: DriverId,
    pub name: DriverName,
    /// 3 characters, uppercase, for narrow displays like a timing tower.
    pub short_name: String,
    /// What announcements call the driver, if not by the first name.
    pub spoken_name: Option<String>,
    /// Only for race control; what is public gets at most the year.
    pub birth_date: Option<BirthDate>,
    /// Made for a run by typing a name or by a sign-up, not (yet) a
    /// regular driver. Counts like any other; only race control sees it.
    pub guest: bool,
}

/// A driver to create, or a driver's new fields. Texts are trimmed and
/// the short name is uppercased when saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct DriverInput {
    /// Not empty; trimmed, with single spaces between words.
    pub first_name: String,
    /// Trimmed like the first name; empty counts as none.
    #[serde(default)]
    pub last_name: Option<String>,
    /// Exactly 3 characters, without spaces; saved in capitals.
    pub short_name: String,
    /// What announcements call the driver, if not by the first name.
    #[serde(default)]
    pub spoken_name: Option<String>,
    /// The birth date as `YYYY-MM-DD`: a real date, not before 1900 and
    /// not in the future; `null` or empty: none. Not given: a new driver
    /// has none, one there keeps theirs.
    #[serde(default, deserialize_with = "given")]
    #[cfg_attr(
        feature = "openapi",
        schema(value_type = Option<String>, example = "1987-05-03")
    )]
    pub birth_date: Option<Option<String>>,
    /// Whether the driver is a guest, listed apart from the regular
    /// drivers. Not given: a new driver is none, one there stays what they
    /// are.
    #[serde(default)]
    pub guest: Option<bool>,
}

/// A field that was given, also as `null`; one left out is `None` by its
/// default.
pub(crate) fn given<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

/// A short name to offer for `name` ("First Last"): the first 3 letters or
/// digits of the last word, uppercased, as in "Max Verstappen" → "VER". If the last word
/// is too short, the letters of the whole name are used. `None` if the
/// name has fewer than 3 letters and digits.
#[cfg(test)]
fn suggest_short_name(name: &str) -> Option<String> {
    let letters = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect()
    };
    let last_word = letters(name.split_whitespace().last().unwrap_or(""));
    let source = if last_word.chars().count() >= 3 {
        last_word
    } else {
        letters(name)
    };
    let short: String = source.chars().take(3).collect();
    (short.chars().count() == 3).then_some(short)
}

impl DriverInput {
    /// A driver named `name` on one line, split as [`DriverName::split`]
    /// does.
    pub fn named(name: &str, short_name: &str) -> Self {
        let name = DriverName::split(name);
        DriverInput {
            first_name: name.first,
            last_name: name.last,
            short_name: short_name.to_owned(),
            spoken_name: None,
            birth_date: None,
            guest: None,
        }
    }

    /// The first and last name as they are saved.
    pub(crate) fn name(&self) -> DriverName {
        DriverName::new(&self.first_name, self.last_name.as_deref())
    }

    /// Whether the input may be saved.
    pub fn is_valid(&self) -> bool {
        self.checked().is_ok()
    }

    /// The input as it is saved, or the first rule it breaks.
    pub(crate) fn checked(&self) -> Result<DriverInput, Invalid> {
        let name = self.name();
        if name.first.is_empty() {
            return Err(Invalid::EmptyName);
        }
        let birth_date = self.birth_date.as_ref();
        let birth_date = birth_date.map(|date| optional_text(date.as_deref()));
        if let Some(Some(date)) = &birth_date {
            BirthDate::parse(date, SystemTime::now()).ok_or(Invalid::BirthDate)?;
        }
        Ok(DriverInput {
            first_name: name.first,
            last_name: name.last,
            short_name: short_name(&self.short_name)?,
            spoken_name: optional_text(self.spoken_name.as_deref()),
            birth_date,
            guest: self.guest,
        })
    }

    /// The driver saved, with what the input may leave open.
    fn with_id(self, id: DriverId, birth_date: Option<String>, guest: bool) -> Driver {
        Driver {
            id,
            name: self.name(),
            short_name: self.short_name,
            spoken_name: self.spoken_name,
            birth_date: birth_date.as_deref().and_then(BirthDate::stored),
            guest,
        }
    }
}

const COLUMNS: &str = "id, first_name, last_name, short_name, spoken_name, birth_date, guest";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Driver> {
    Ok(Driver {
        id: DriverId(row.get(0)?),
        name: DriverName {
            first: row.get(1)?,
            last: row.get(2)?,
        },
        short_name: row.get(3)?,
        spoken_name: row.get(4)?,
        birth_date: row
            .get::<_, Option<String>>(5)?
            .as_deref()
            .and_then(BirthDate::stored),
        guest: row.get(6)?,
    })
}

impl Database {
    pub fn create_driver(&self, input: &DriverInput) -> Result<Driver, RecordError> {
        self.create_driver_as(None, input)
    }

    /// Creates a driver with the id they had when they were deleted here, so
    /// that what still names it means them again; `None`: with a new one.
    pub(crate) fn create_driver_as(
        &self,
        id: Option<DriverId>,
        input: &DriverInput,
    ) -> Result<Driver, RecordError> {
        let input = input.checked()?;
        let guest = input.guest.unwrap_or(false);
        let birth_date = input.birth_date.clone().flatten();
        self.conn().execute(
            "INSERT INTO drivers
                 (first_name, last_name, short_name, spoken_name, birth_date, guest, id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                input.first_name,
                input.last_name,
                input.short_name,
                input.spoken_name,
                birth_date,
                guest,
                id.map(|id| id.0)
            ],
        )?;
        let id = DriverId(self.conn().last_insert_rowid());
        Ok(input.with_id(id, birth_date, guest))
    }

    pub fn driver(&self, id: DriverId) -> Result<Option<Driver>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM drivers WHERE id = ?1"),
                [id.0],
                from_row,
            )
            .optional()?)
    }

    /// All drivers, sorted by first and then last name, ignoring case.
    pub fn drivers(&self) -> Result<Vec<Driver>, DbError> {
        let mut statement = self
            .conn()
            .prepare(&format!("SELECT {COLUMNS} FROM drivers"))?;
        let mut drivers = statement
            .query_map([], from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        drivers.sort_by_cached_key(|driver| {
            let last = driver.name.last.as_deref().unwrap_or_default();
            (
                driver.name.first.to_lowercase(),
                last.to_lowercase(),
                driver.id,
            )
        });
        Ok(drivers)
    }

    /// Gives the driver `id` the fields of `input`; a birth date and
    /// whether they are a guest stay if `input` does not say.
    pub fn update_driver(&self, id: DriverId, input: &DriverInput) -> Result<Driver, RecordError> {
        let input = input.checked()?;
        let (birth_date, guest) = self
            .conn()
            .query_row(
                "UPDATE drivers
             SET first_name = ?2, last_name = ?3, short_name = ?4, spoken_name = ?5,
                 birth_date = CASE WHEN ?6 THEN ?7 ELSE birth_date END,
                 guest = coalesce(?8, guest)
             WHERE id = ?1
             RETURNING birth_date, guest",
                params![
                    id.0,
                    input.first_name,
                    input.last_name,
                    input.short_name,
                    input.spoken_name,
                    input.birth_date.is_some(),
                    input.birth_date.clone().flatten(),
                    input.guest
                ],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or(RecordError::NotFound)?;
        Ok(input.with_id(id, birth_date, guest))
    }

    /// Deletes the driver and their photo, and takes them off any lane.
    /// If the photo cannot be deleted, the driver is kept.
    pub fn delete_driver(&self, id: DriverId, photos: &Photos) -> Result<(), RecordError> {
        crate::lap_log::laps_touched();
        self.atomically(|db| {
            if db
                .conn()
                .execute("DELETE FROM drivers WHERE id = ?1", [id.0])?
                == 0
            {
                return Err(RecordError::NotFound);
            }
            photos.remove(id).map_err(RecordError::Io)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, short_name: &str) -> DriverInput {
        DriverInput::named(name, short_name)
    }

    #[test]
    fn one_text_splits_before_its_last_word() {
        let split = |text: &str| {
            let name = DriverName::split(text);
            (name.first, name.last)
        };
        let name = |first: &str, last: Option<&str>| (first.to_owned(), last.map(str::to_owned));
        assert_eq!(split("Anna Schmidt"), name("Anna", Some("Schmidt")));
        assert_eq!(split("Anna"), name("Anna", None));
        assert_eq!(
            split("  Jan  Peter\tvan der   Berg "),
            name("Jan Peter van der", Some("Berg"))
        );
        assert_eq!(split("Jörg\u{a0}Öztürk"), name("Jörg", Some("Öztürk")));
        assert_eq!(split("  "), name("", None));
    }

    #[test]
    fn a_name_on_one_line_has_both_parts() {
        assert_eq!(DriverName::split(" Anna   Schmidt ").full(), "Anna Schmidt");
        assert_eq!(DriverName::new("Anna", Some(" ")).full(), "Anna");
        assert_eq!(DriverName::new("Anna  Lena", None).full(), "Anna Lena");
    }

    fn invalid(result: Result<Driver, RecordError>) -> Invalid {
        match result {
            Err(RecordError::Invalid(invalid)) => invalid,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn a_created_driver_can_be_read_back() {
        let db = Database::open_in_memory().unwrap();
        let created = db
            .create_driver(&DriverInput {
                first_name: "Anna".to_owned(),
                last_name: Some("Schmidt".to_owned()),
                short_name: "SMI".to_owned(),
                spoken_name: Some("Anna Schmitt".to_owned()),
                birth_date: None,
                guest: None,
            })
            .unwrap();
        assert_eq!(created.name, DriverName::new("Anna", Some("Schmidt")));
        assert_eq!(created.short_name, "SMI");
        assert_eq!(created.spoken_name.as_deref(), Some("Anna Schmitt"));
        assert_eq!(db.driver(created.id).unwrap(), Some(created));
    }

    #[test]
    fn texts_are_trimmed_and_the_short_name_uppercased() {
        let db = Database::open_in_memory().unwrap();
        let driver = db
            .create_driver(&DriverInput {
                first_name: "  Jörg   Uwe ".to_owned(),
                last_name: Some(" von  Öztürk ".to_owned()),
                short_name: " öz1 ".to_owned(),
                spoken_name: Some("   ".to_owned()),
                birth_date: None,
                guest: None,
            })
            .unwrap();
        assert_eq!(driver.name.first, "Jörg Uwe");
        assert_eq!(driver.name.last.as_deref(), Some("von Öztürk"));
        assert_eq!(driver.short_name, "ÖZ1");
        assert_eq!(driver.spoken_name, None);
    }

    #[test]
    fn a_driver_needs_a_first_name_but_no_last_name() {
        let db = Database::open_in_memory().unwrap();
        let only_last = DriverInput {
            last_name: Some("Berg".to_owned()),
            ..input(" ", "BER")
        };
        assert_eq!(invalid(db.create_driver(&only_last)), Invalid::EmptyName);
        let only_first = DriverInput {
            last_name: Some("  ".to_owned()),
            ..input("Anna", "ANN")
        };
        assert_eq!(db.create_driver(&only_first).unwrap().name.last, None);
        assert_eq!(
            invalid(db.create_driver(&input("  ", "ABC"))),
            Invalid::EmptyName
        );
    }

    #[test]
    fn a_short_name_has_exactly_3_characters_without_spaces() {
        let db = Database::open_in_memory().unwrap();
        for short_name in ["", "AB", "ABCD", "A B", "AB\t"] {
            assert_eq!(
                invalid(db.create_driver(&input("Anna", short_name))),
                Invalid::ShortName,
                "{short_name:?}"
            );
        }
        // "ß" uppercases to "SS", which would make 4 characters.
        assert_eq!(
            invalid(db.create_driver(&input("Anna", "aßb"))),
            Invalid::ShortName
        );
    }

    #[test]
    fn missing_drivers_are_none() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.driver(DriverId(42)).unwrap(), None);
    }

    #[test]
    fn drivers_are_listed_by_first_then_last_name_ignoring_case() {
        let db = Database::open_in_memory().unwrap();
        for (name, short) in [
            ("zoe", "ZOE"),
            ("Max Mustermann", "MUS"),
            ("max berg", "BER"),
            ("Max", "MAX"),
            ("anton", "ANT"),
        ] {
            db.create_driver(&input(name, short)).unwrap();
        }
        let names: Vec<_> = db
            .drivers()
            .unwrap()
            .into_iter()
            .map(|driver| driver.name.full())
            .collect();
        assert_eq!(names, ["anton", "Max", "max berg", "Max Mustermann", "zoe"]);
    }

    #[test]
    fn an_update_replaces_every_field() {
        let db = Database::open_in_memory().unwrap();
        let mut first = input("Anna", "ANN");
        first.spoken_name = Some("Anna".to_owned());
        let driver = db.create_driver(&first).unwrap();
        let updated = db
            .update_driver(driver.id, &input("Anna Berg", "ber"))
            .unwrap();
        assert_eq!(
            updated,
            Driver {
                id: driver.id,
                name: DriverName::new("Anna", Some("Berg")),
                short_name: "BER".to_owned(),
                spoken_name: None,
                birth_date: None,
                guest: false,
            }
        );
        assert_eq!(db.driver(driver.id).unwrap(), Some(updated));
    }

    #[test]
    fn an_update_is_validated() {
        let db = Database::open_in_memory().unwrap();
        let driver = db.create_driver(&input("Anna", "ANN")).unwrap();
        assert_eq!(
            invalid(db.update_driver(driver.id, &input("", "ANN"))),
            Invalid::EmptyName
        );
        assert_eq!(db.driver(driver.id).unwrap(), Some(driver));
    }

    #[test]
    fn updating_a_missing_driver_is_not_found() {
        let db = Database::open_in_memory().unwrap();
        let result = db.update_driver(DriverId(7), &input("Anna", "ANN"));
        assert!(matches!(result, Err(RecordError::NotFound)), "{result:?}");
    }

    #[test]
    fn deleting_a_driver_removes_them_and_their_photo() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        let db = Database::open_in_memory().unwrap();
        let driver = db.create_driver(&input("Anna", "ANN")).unwrap();
        let other = db.create_driver(&input("Bea", "BEA")).unwrap();
        photos
            .save(driver.id, &crate::photos::tests::png())
            .unwrap();
        photos.save(other.id, &crate::photos::tests::png()).unwrap();

        db.delete_driver(driver.id, &photos).unwrap();

        assert_eq!(db.driver(driver.id).unwrap(), None);
        assert!(photos.find(driver.id).unwrap().is_none());
        assert!(photos.find(other.id).unwrap().is_some());
    }

    #[test]
    fn deleting_a_missing_driver_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let result = db.delete_driver(DriverId(7), &Photos::new(dir.path()));
        assert!(matches!(result, Err(RecordError::NotFound)), "{result:?}");
    }

    #[test]
    fn ids_of_deleted_drivers_are_not_reused() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let first = db.create_driver(&input("Anna", "ANN")).unwrap();
        db.delete_driver(first.id, &Photos::new(dir.path()))
            .unwrap();
        let second = db.create_driver(&input("Bea", "BEA")).unwrap();
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn suggested_short_names() {
        assert_eq!(suggest_short_name("Max Verstappen").as_deref(), Some("VER"));
        assert_eq!(suggest_short_name("  lewis  ").as_deref(), Some("LEW"));
        assert_eq!(suggest_short_name("Jörg Öztürk").as_deref(), Some("ÖZT"));
        assert_eq!(suggest_short_name("Anna-Lena Li").as_deref(), Some("ANN"));
        assert_eq!(suggest_short_name("O'Neil").as_deref(), Some("ONE"));
        assert_eq!(suggest_short_name("Car 7").as_deref(), Some("CAR"));
        assert_eq!(suggest_short_name("Strauß").as_deref(), Some("STR"));
        assert_eq!(suggest_short_name("Weiß").as_deref(), Some("WEI"));
        assert_eq!(suggest_short_name("Al").as_deref(), None);
        assert_eq!(suggest_short_name("").as_deref(), None);
    }

    #[test]
    fn a_suggested_short_name_is_accepted() {
        let db = Database::open_in_memory().unwrap();
        let name = "Lukas Groß";
        let short_name = suggest_short_name(name).unwrap();
        let driver = db.create_driver(&input(name, &short_name)).unwrap();
        assert_eq!(driver.short_name, "GRO");
    }

    #[test]
    fn a_birth_date_is_optional_and_a_real_date() {
        let db = Database::open_in_memory().unwrap();
        let dated = |date: &str| DriverInput {
            birth_date: Some(Some(date.to_owned())),
            ..input("Jonas Keller", "JKE")
        };
        let jonas = db.create_driver(&dated(" 1987-05-03 ")).unwrap();
        assert_eq!(jonas.birth_date.as_ref().unwrap().as_str(), "1987-05-03");
        assert_eq!(db.driver(jonas.id).unwrap().unwrap(), jonas);
        for date in ["1987-02-30", "1899-12-31", "2999-01-01", "3.5.1987"] {
            assert_eq!(invalid(db.create_driver(&dated(date))), Invalid::BirthDate);
        }
        // Changed by one who knows of no birth dates.
        let undated = input("Jonas Keller", "JON");
        let changed = db.update_driver(jonas.id, &undated).unwrap();
        assert_eq!(changed.birth_date, jonas.birth_date);
        assert_eq!(db.driver(jonas.id).unwrap().unwrap(), changed);
        // Empty is none, as is `null`.
        let null = DriverInput {
            birth_date: Some(None),
            ..undated
        };
        for none in [dated(""), null] {
            db.update_driver(jonas.id, &dated("1987-05-03")).unwrap();
            let jonas = db.update_driver(jonas.id, &none).unwrap();
            assert_eq!(jonas.birth_date, None);
            assert_eq!(db.driver(jonas.id).unwrap().unwrap(), jonas);
        }
    }

    #[test]
    fn a_guest_stays_one_until_told_otherwise() {
        let db = Database::open_in_memory().unwrap();
        assert!(!db.create_driver(&input("Anna", "ANN")).unwrap().guest);
        let guest = |guest: Option<bool>| DriverInput {
            guest,
            ..input("Pia Lang", "PIA")
        };
        let pia = db.create_driver(&guest(Some(true))).unwrap();
        assert!(pia.guest);
        assert_eq!(db.driver(pia.id).unwrap().unwrap(), pia);
        // Changed by one who knows of no guests.
        assert!(db.update_driver(pia.id, &guest(None)).unwrap().guest);
        assert!(!db.update_driver(pia.id, &guest(Some(false))).unwrap().guest);
        assert!(!db.driver(pia.id).unwrap().unwrap().guest);
        assert!(!db.update_driver(pia.id, &guest(None)).unwrap().guest);
    }
}
