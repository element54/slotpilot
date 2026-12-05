//! Local users with their role, and their login sessions.
//!
//! Only password hashes are stored, never passwords; hashing is up to the
//! caller. Sessions are stored by the hash of their token, so the file does
//! not hold usable tokens either. Times are Unix seconds, given by the caller.

use std::fmt;

use rusqlite::{OptionalExtension, Row, TransactionBehavior, params};

use crate::db::{Database, DbError};

/// The tables for users, sessions and settings.
pub(crate) const MIGRATION: &str = "
CREATE TABLE users (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    role TEXT NOT NULL CHECK (role IN ('admin', 'race_control')),
    password_hash TEXT NOT NULL
);
CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
);
CREATE INDEX sessions_user_id ON sessions (user_id);
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
INSERT INTO settings (key, value) VALUES ('session_lifetime_s', '43200');
";

/// What a user may do. Spectators and drivers have no user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// Runs races: race control, race profiles, drivers and cars.
    RaceControl,
    /// Everything, including track profiles and users.
    Admin,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::RaceControl => "race_control",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "admin" => Some(Role::Admin),
            "race_control" => Some(Role::RaceControl),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub role: Role,
}

#[derive(Debug)]
pub enum UserError {
    Db(DbError),
    /// The first administrator exists already.
    SetupDone,
    /// Another user has that name (ignoring case).
    NameTaken,
    UnknownUser,
    /// The change would leave no administrator.
    LastAdmin,
}

impl fmt::Display for UserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UserError::Db(error) => error.fmt(f),
            UserError::SetupDone => write!(f, "users exist already"),
            UserError::NameTaken => write!(f, "the name is taken"),
            UserError::UnknownUser => write!(f, "no such user"),
            UserError::LastAdmin => write!(f, "the last administrator must stay"),
        }
    }
}

impl std::error::Error for UserError {}

impl From<DbError> for UserError {
    fn from(error: DbError) -> Self {
        UserError::Db(error)
    }
}

impl From<rusqlite::Error> for UserError {
    fn from(error: rusqlite::Error) -> Self {
        if is_unique_violation(&error) {
            UserError::NameTaken
        } else {
            UserError::Db(error.into())
        }
    }
}

fn is_unique_violation(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(e, _)
            if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
    )
}

const USER_COLUMNS: &str = "id, name, role";

fn user_from_row(row: &Row<'_>) -> rusqlite::Result<User> {
    let role: String = row.get(2)?;
    Ok(User {
        id: row.get(0)?,
        name: row.get(1)?,
        // The table only allows known roles.
        role: Role::parse(&role).unwrap_or(Role::RaceControl),
    })
}

impl Database {
    /// Whether any user exists. Without one, the first administrator can be
    /// created.
    pub fn has_users(&self) -> Result<bool, DbError> {
        Ok(self
            .conn()
            .query_row("SELECT EXISTS (SELECT 1 FROM users)", [], |row| row.get(0))?)
    }

    /// Creates the first administrator, but only while no user exists.
    pub fn create_first_admin(
        &mut self,
        name: &str,
        password_hash: &str,
    ) -> Result<User, UserError> {
        // An immediate transaction locks out other writers between the
        // check and the insert, so two first administrators cannot appear.
        let tx = self
            .conn_mut()
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let exists: bool =
            tx.query_row("SELECT EXISTS (SELECT 1 FROM users)", [], |row| row.get(0))?;
        if exists {
            return Err(UserError::SetupDone);
        }
        let user = insert_user(&tx, name, Role::Admin, password_hash)?;
        tx.commit()?;
        Ok(user)
    }

    pub fn create_user(
        &mut self,
        name: &str,
        role: Role,
        password_hash: &str,
    ) -> Result<User, UserError> {
        insert_user(self.conn(), name, role, password_hash)
    }

    /// Every user, sorted by name.
    pub fn users(&self) -> Result<Vec<User>, DbError> {
        let mut statement = self.conn().prepare(&format!(
            "SELECT {USER_COLUMNS} FROM users ORDER BY name, id"
        ))?;
        let users = statement
            .query_map([], user_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(users)
    }

    pub fn user(&self, id: i64) -> Result<Option<User>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {USER_COLUMNS} FROM users WHERE id = ?1"),
                [id],
                user_from_row,
            )
            .optional()?)
    }

    /// The user with that name (ignoring case).
    pub fn user_by_name(&self, name: &str) -> Result<Option<User>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {USER_COLUMNS} FROM users WHERE name = ?1"),
                [name],
                user_from_row,
            )
            .optional()?)
    }

    /// The stored password hash of a user.
    pub fn password_hash(&self, id: i64) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT password_hash FROM users WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_password_hash(&mut self, id: i64, password_hash: &str) -> Result<(), UserError> {
        let changed = self.conn().execute(
            "UPDATE users SET password_hash = ?2 WHERE id = ?1",
            params![id, password_hash],
        )?;
        if changed == 0 {
            return Err(UserError::UnknownUser);
        }
        Ok(())
    }

    /// Changes a user's role. The last administrator keeps theirs.
    pub fn set_role(&mut self, id: i64, role: Role) -> Result<User, UserError> {
        let tx = self
            .conn_mut()
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let user = tx
            .query_row(
                &format!("SELECT {USER_COLUMNS} FROM users WHERE id = ?1"),
                [id],
                user_from_row,
            )
            .optional()?
            .ok_or(UserError::UnknownUser)?;
        if user.role == Role::Admin && role != Role::Admin && admin_count(&tx)? <= 1 {
            return Err(UserError::LastAdmin);
        }
        tx.execute(
            "UPDATE users SET role = ?2 WHERE id = ?1",
            params![id, role.as_str()],
        )?;
        tx.commit()?;
        Ok(User { role, ..user })
    }

    /// Deletes a user and their sessions. The last administrator stays.
    pub fn delete_user(&mut self, id: i64) -> Result<(), UserError> {
        let tx = self
            .conn_mut()
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let role: String = tx
            .query_row("SELECT role FROM users WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?
            .ok_or(UserError::UnknownUser)?;
        if Role::parse(&role) == Some(Role::Admin) && admin_count(&tx)? <= 1 {
            return Err(UserError::LastAdmin);
        }
        tx.execute("DELETE FROM users WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Stores a new session. Expired sessions are cleared out on the way.
    pub fn create_session(
        &mut self,
        token_hash: &str,
        user_id: i64,
        expires_at: i64,
        now: i64,
    ) -> Result<(), DbError> {
        let tx = self.conn_mut().transaction()?;
        tx.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now])?;
        tx.execute(
            "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?1, ?2, ?3)",
            params![token_hash, user_id, expires_at],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The user of a session that has not expired at `now`.
    pub fn session_user(&self, token_hash: &str, now: i64) -> Result<Option<User>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT users.id, users.name, users.role FROM sessions
                 JOIN users ON users.id = sessions.user_id
                 WHERE sessions.token_hash = ?1 AND sessions.expires_at > ?2",
                params![token_hash, now],
                user_from_row,
            )
            .optional()?)
    }

    pub fn delete_session(&mut self, token_hash: &str) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM sessions WHERE token_hash = ?1", [token_hash])?;
        Ok(())
    }

    /// Ends every session of a user, except the one with `keep` if given.
    pub fn delete_sessions_of(&mut self, user_id: i64, keep: Option<&str>) -> Result<(), DbError> {
        self.conn().execute(
            "DELETE FROM sessions WHERE user_id = ?1 AND token_hash IS NOT ?2",
            params![user_id, keep],
        )?;
        Ok(())
    }
}

fn insert_user(
    conn: &rusqlite::Connection,
    name: &str,
    role: Role,
    password_hash: &str,
) -> Result<User, UserError> {
    conn.execute(
        "INSERT INTO users (name, role, password_hash) VALUES (?1, ?2, ?3)",
        params![name, role.as_str(), password_hash],
    )?;
    Ok(User {
        id: conn.last_insert_rowid(),
        name: name.to_owned(),
        role,
    })
}

fn admin_count(conn: &rusqlite::Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM users WHERE role = 'admin'",
        [],
        |row| row.get(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Database {
        Database::open_in_memory().unwrap()
    }

    #[test]
    fn roles_are_written_and_read_as_text() {
        for role in [Role::Admin, Role::RaceControl] {
            assert_eq!(Role::parse(role.as_str()), Some(role));
        }
        assert_eq!(Role::parse("spectator"), None);
        assert!(Role::Admin > Role::RaceControl);
    }

    #[test]
    fn the_first_admin_is_created_only_while_no_user_exists() {
        let mut db = db();
        assert!(!db.has_users().unwrap());
        let admin = db.create_first_admin("Anna", "hash").unwrap();
        assert_eq!(admin.role, Role::Admin);
        assert!(db.has_users().unwrap());
        assert!(matches!(
            db.create_first_admin("Bert", "hash"),
            Err(UserError::SetupDone)
        ));
        assert_eq!(db.users().unwrap(), vec![admin]);
    }

    #[test]
    fn names_are_unique_ignoring_case() {
        let mut db = db();
        db.create_first_admin("Anna", "hash").unwrap();
        assert!(matches!(
            db.create_user("anna", Role::RaceControl, "hash"),
            Err(UserError::NameTaken)
        ));
        let anna = db.user_by_name("ANNA").unwrap().unwrap();
        assert_eq!(anna.name, "Anna");
    }

    #[test]
    fn users_are_listed_by_name() {
        let mut db = db();
        db.create_first_admin("Zoe", "hash").unwrap();
        db.create_user("Max", Role::RaceControl, "hash").unwrap();
        let names: Vec<_> = db.users().unwrap().into_iter().map(|u| u.name).collect();
        assert_eq!(names, ["Max", "Zoe"]);
    }

    #[test]
    fn password_hashes_are_stored_and_replaced() {
        let mut db = db();
        let anna = db.create_first_admin("Anna", "old").unwrap();
        assert_eq!(db.password_hash(anna.id).unwrap().as_deref(), Some("old"));
        db.set_password_hash(anna.id, "new").unwrap();
        assert_eq!(db.password_hash(anna.id).unwrap().as_deref(), Some("new"));
        assert!(matches!(
            db.set_password_hash(99, "x"),
            Err(UserError::UnknownUser)
        ));
    }

    #[test]
    fn the_last_admin_cannot_be_demoted_or_deleted() {
        let mut db = db();
        let anna = db.create_first_admin("Anna", "hash").unwrap();
        assert!(matches!(
            db.set_role(anna.id, Role::RaceControl),
            Err(UserError::LastAdmin)
        ));
        assert!(matches!(db.delete_user(anna.id), Err(UserError::LastAdmin)));

        let max = db.create_user("Max", Role::RaceControl, "hash").unwrap();
        db.set_role(max.id, Role::Admin).unwrap();
        assert_eq!(
            db.set_role(anna.id, Role::RaceControl).unwrap().role,
            Role::RaceControl
        );
        assert!(matches!(db.delete_user(max.id), Err(UserError::LastAdmin)));
        db.delete_user(anna.id).unwrap();
        assert_eq!(db.user(anna.id).unwrap(), None);
    }

    #[test]
    fn unknown_users_are_reported() {
        let mut db = db();
        assert!(matches!(db.delete_user(7), Err(UserError::UnknownUser)));
        assert!(matches!(
            db.set_role(7, Role::Admin),
            Err(UserError::UnknownUser)
        ));
    }

    #[test]
    fn sessions_belong_to_a_user_until_they_expire() {
        let mut db = db();
        let anna = db.create_first_admin("Anna", "hash").unwrap();
        db.create_session("t1", anna.id, 100, 0).unwrap();
        assert_eq!(db.session_user("t1", 99).unwrap(), Some(anna.clone()));
        assert_eq!(db.session_user("t1", 100).unwrap(), None);
        assert_eq!(db.session_user("other", 0).unwrap(), None);
    }

    #[test]
    fn sessions_follow_role_changes() {
        let mut db = db();
        db.create_first_admin("Anna", "hash").unwrap();
        let max = db.create_user("Max", Role::RaceControl, "hash").unwrap();
        db.create_session("t", max.id, 100, 0).unwrap();
        db.set_role(max.id, Role::Admin).unwrap();
        assert_eq!(db.session_user("t", 0).unwrap().unwrap().role, Role::Admin);
    }

    #[test]
    fn sessions_end_on_logout_deletion_and_on_request() {
        let mut db = db();
        let anna = db.create_first_admin("Anna", "hash").unwrap();
        let max = db.create_user("Max", Role::RaceControl, "hash").unwrap();
        db.create_session("a1", anna.id, 100, 0).unwrap();
        db.create_session("a2", anna.id, 100, 0).unwrap();
        db.create_session("a3", anna.id, 100, 0).unwrap();
        db.create_session("m", max.id, 100, 0).unwrap();

        db.delete_session("a1").unwrap();
        assert_eq!(db.session_user("a1", 0).unwrap(), None);

        db.delete_sessions_of(anna.id, Some("a2")).unwrap();
        assert!(db.session_user("a2", 0).unwrap().is_some());
        assert_eq!(db.session_user("a3", 0).unwrap(), None);
        db.delete_sessions_of(anna.id, None).unwrap();
        assert_eq!(db.session_user("a2", 0).unwrap(), None);

        db.delete_user(max.id).unwrap();
        assert_eq!(db.session_user("m", 0).unwrap(), None);
    }

    #[test]
    fn expired_sessions_are_cleared_when_a_new_one_starts() {
        let mut db = db();
        let anna = db.create_first_admin("Anna", "hash").unwrap();
        db.create_session("old", anna.id, 10, 0).unwrap();
        db.create_session("new", anna.id, 100, 50).unwrap();
        let count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }
}
