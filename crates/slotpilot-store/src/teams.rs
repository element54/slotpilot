//! Teams: drivers who share a car and take turns at the controller. A team
//! is created once and put on a lane like a driver; race control may also
//! put several drivers on a lane without a saved team.

use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Database, DbError};
use crate::drivers::DriverId;
use crate::record::{Invalid, RecordError, optional_text, required_name, short_name};

/// Migration 9: teams with their drivers in order, and a team and further
/// drivers on each lane. The driver of `lane_assignments` is the one who
/// starts; `lane_drivers` lists the others in the order they are offered.
pub(crate) const MIGRATION: &str = "
    CREATE TABLE teams (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        short_name TEXT NOT NULL,
        spoken_name TEXT
    ) STRICT;
    CREATE TABLE team_members (
        team_id INTEGER NOT NULL REFERENCES teams (id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        driver_id INTEGER NOT NULL REFERENCES drivers (id) ON DELETE CASCADE,
        PRIMARY KEY (team_id, driver_id)
    ) STRICT;
    ALTER TABLE lane_assignments
        ADD COLUMN team_id INTEGER REFERENCES teams (id) ON DELETE SET NULL;
    CREATE TABLE lane_drivers (
        lane INTEGER NOT NULL CHECK (lane >= 0 AND lane < 8),
        position INTEGER NOT NULL,
        driver_id INTEGER NOT NULL REFERENCES drivers (id) ON DELETE CASCADE,
        PRIMARY KEY (lane, driver_id)
    ) STRICT;
";

/// A team's id, assigned by the database. Ids of deleted teams are not
/// reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TeamId(pub i64);

/// A saved team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Team {
    pub id: TeamId,
    pub name: String,
    /// 3 characters, uppercase, as for drivers.
    pub short_name: String,
    /// How speech output pronounces the name, if not like `name`.
    pub spoken_name: Option<String>,
    /// The team's drivers in the order they usually drive.
    pub members: Vec<DriverId>,
}

/// What the user enters to create or change a team.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TeamInput {
    pub name: String,
    pub short_name: String,
    pub spoken_name: Option<String>,
    pub members: Vec<DriverId>,
}

impl TeamInput {
    fn checked(&self, db: &Database) -> Result<TeamInput, RecordError> {
        let input = TeamInput {
            name: required_name(&self.name)?,
            short_name: short_name(&self.short_name)?,
            spoken_name: optional_text(self.spoken_name.as_deref()),
            members: self.members.clone(),
        };
        db.check_drivers(&input.members)?;
        Ok(input)
    }

    fn with_id(self, id: TeamId) -> Team {
        Team {
            id,
            name: self.name,
            short_name: self.short_name,
            spoken_name: self.spoken_name,
            members: self.members,
        }
    }
}

const COLUMNS: &str = "id, name, short_name, spoken_name";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Team> {
    Ok(Team {
        id: TeamId(row.get(0)?),
        name: row.get(1)?,
        short_name: row.get(2)?,
        spoken_name: row.get(3)?,
        members: Vec::new(),
    })
}

impl Database {
    /// Checks that every driver exists and none is listed twice.
    pub(crate) fn check_drivers(&self, drivers: &[DriverId]) -> Result<(), RecordError> {
        for (index, id) in drivers.iter().enumerate() {
            if drivers[..index].contains(id) {
                return Err(Invalid::DriverTwice(*id).into());
            }
            if self.driver(*id)?.is_none() {
                return Err(Invalid::UnknownDriver(*id).into());
            }
        }
        Ok(())
    }

    pub fn create_team(&self, input: &TeamInput) -> Result<Team, RecordError> {
        let input = input.checked(self)?;
        let tx = self.conn().unchecked_transaction()?;
        tx.execute(
            "INSERT INTO teams (name, short_name, spoken_name) VALUES (?1, ?2, ?3)",
            params![input.name, input.short_name, input.spoken_name],
        )?;
        let id = TeamId(tx.last_insert_rowid());
        self.write_members(id, &input.members)?;
        tx.commit()?;
        Ok(input.with_id(id))
    }

    fn write_members(&self, team: TeamId, members: &[DriverId]) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM team_members WHERE team_id = ?1", [team.0])?;
        for (position, driver) in members.iter().enumerate() {
            self.conn().execute(
                "INSERT INTO team_members (team_id, position, driver_id) VALUES (?1, ?2, ?3)",
                params![team.0, position as i64, driver.0],
            )?;
        }
        Ok(())
    }

    fn members(&self, team: TeamId) -> Result<Vec<DriverId>, DbError> {
        let mut statement = self
            .conn()
            .prepare("SELECT driver_id FROM team_members WHERE team_id = ?1 ORDER BY position")?;
        let members = statement
            .query_map([team.0], |row| row.get(0).map(DriverId))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(members)
    }

    pub fn team(&self, id: TeamId) -> Result<Option<Team>, DbError> {
        let team = self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM teams WHERE id = ?1"),
                [id.0],
                from_row,
            )
            .optional()?;
        match team {
            Some(mut team) => {
                team.members = self.members(team.id)?;
                Ok(Some(team))
            }
            None => Ok(None),
        }
    }

    /// All teams, sorted by name, ignoring case.
    pub fn teams(&self) -> Result<Vec<Team>, DbError> {
        let mut statement = self
            .conn()
            .prepare(&format!("SELECT {COLUMNS} FROM teams"))?;
        let mut teams = statement
            .query_map([], from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        for team in &mut teams {
            team.members = self.members(team.id)?;
        }
        teams.sort_by_cached_key(|team| (team.name.to_lowercase(), team.id));
        Ok(teams)
    }

    pub fn update_team(&self, id: TeamId, input: &TeamInput) -> Result<Team, RecordError> {
        let input = input.checked(self)?;
        let tx = self.conn().unchecked_transaction()?;
        let changed = tx.execute(
            "UPDATE teams SET name = ?2, short_name = ?3, spoken_name = ?4 WHERE id = ?1",
            params![id.0, input.name, input.short_name, input.spoken_name],
        )?;
        if changed == 0 {
            return Err(RecordError::NotFound);
        }
        self.write_members(id, &input.members)?;
        tx.commit()?;
        Ok(input.with_id(id))
    }

    /// Deletes the team and takes it off any lane; its drivers stay.
    pub fn delete_team(&self, id: TeamId) -> Result<(), RecordError> {
        if self
            .conn()
            .execute("DELETE FROM teams WHERE id = ?1", [id.0])?
            == 0
        {
            return Err(RecordError::NotFound);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::DriverInput;
    use crate::photos::Photos;

    fn driver(db: &Database, name: &str) -> DriverId {
        db.create_driver(&DriverInput {
            name: name.to_owned(),
            short_name: name[..3].to_owned(),
            spoken_name: None,
        })
        .unwrap()
        .id
    }

    fn input(name: &str, short_name: &str, members: &[DriverId]) -> TeamInput {
        TeamInput {
            name: name.to_owned(),
            short_name: short_name.to_owned(),
            spoken_name: None,
            members: members.to_vec(),
        }
    }

    fn invalid(result: Result<Team, RecordError>) -> Invalid {
        match result {
            Err(RecordError::Invalid(invalid)) => invalid,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn a_created_team_keeps_its_drivers_in_order() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let bea = driver(&db, "Bea");
        let team = db
            .create_team(&TeamInput {
                name: " Red Bulls ".to_owned(),
                short_name: "rbu".to_owned(),
                spoken_name: Some("Red Bulls".to_owned()),
                members: vec![bea, anna],
            })
            .unwrap();
        assert_eq!(team.name, "Red Bulls");
        assert_eq!(team.short_name, "RBU");
        assert_eq!(team.members, [bea, anna]);
        assert_eq!(db.team(team.id).unwrap(), Some(team.clone()));
        assert_eq!(db.teams().unwrap(), [team]);
    }

    #[test]
    fn a_team_needs_a_name_short_name_and_existing_drivers_once_each() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        assert_eq!(
            invalid(db.create_team(&input("", "ABC", &[]))),
            Invalid::EmptyName
        );
        assert_eq!(
            invalid(db.create_team(&input("A", "AB", &[]))),
            Invalid::ShortName
        );
        assert_eq!(
            invalid(db.create_team(&input("A", "ABC", &[DriverId(99)]))),
            Invalid::UnknownDriver(DriverId(99))
        );
        assert_eq!(
            invalid(db.create_team(&input("A", "ABC", &[anna, anna]))),
            Invalid::DriverTwice(anna)
        );
        assert!(db.teams().unwrap().is_empty());
    }

    #[test]
    fn teams_are_listed_by_name_ignoring_case() {
        let db = Database::open_in_memory().unwrap();
        for (name, short) in [("zebras", "ZEB"), ("Bears", "BEA"), ("ants", "ANT")] {
            db.create_team(&input(name, short, &[])).unwrap();
        }
        let names: Vec<_> = db.teams().unwrap().into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["ants", "Bears", "zebras"]);
    }

    #[test]
    fn an_update_replaces_name_and_drivers() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let bea = driver(&db, "Bea");
        let team = db.create_team(&input("A", "AAA", &[anna])).unwrap();
        let updated = db
            .update_team(team.id, &input("B", "BBB", &[bea, anna]))
            .unwrap();
        assert_eq!(db.team(team.id).unwrap(), Some(updated.clone()));
        assert_eq!(updated.members, [bea, anna]);
        assert!(matches!(
            db.update_team(TeamId(99), &input("B", "BBB", &[])),
            Err(RecordError::NotFound)
        ));
    }

    #[test]
    fn deleting_a_driver_takes_them_out_of_their_team() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let bea = driver(&db, "Bea");
        let team = db.create_team(&input("A", "AAA", &[anna, bea])).unwrap();
        db.delete_driver(anna, &Photos::new(dir.path())).unwrap();
        assert_eq!(db.team(team.id).unwrap().unwrap().members, [bea]);
    }

    #[test]
    fn deleting_a_team_keeps_its_drivers() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let team = db.create_team(&input("A", "AAA", &[anna])).unwrap();
        db.delete_team(team.id).unwrap();
        assert_eq!(db.team(team.id).unwrap(), None);
        assert!(db.driver(anna).unwrap().is_some());
        assert!(matches!(
            db.delete_team(team.id),
            Err(RecordError::NotFound)
        ));
    }
}
