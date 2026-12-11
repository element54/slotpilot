//! API tokens: logins for programs, each with a name and a role, made by an
//! administrator. Only the hash of a token's secret is stored, never the
//! secret; hashing is up to the caller, as for sessions. Times are Unix
//! seconds, given by the caller.

use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Database, DbError};
use crate::users::Role;

/// The table of API tokens.
pub(crate) const MIGRATION: &str = "
CREATE TABLE api_tokens (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'race_control')),
    secret_hash TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    created_by TEXT NOT NULL,
    last_used_at INTEGER,
    expires_at INTEGER
);
";

/// An API token as stored, without its secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiToken {
    pub id: i64,
    /// What the token is for, as the administrator named it.
    pub name: String,
    /// The role a request with the token has.
    pub role: Role,
    pub created_at: i64,
    /// The name of the user who made it, as it was then.
    pub created_by: String,
    /// When it was last used, roughly (see [`Database::touch_api_token`]).
    pub last_used_at: Option<i64>,
    /// From when on it no longer counts; `None` for never.
    pub expires_at: Option<i64>,
}

/// A token to store.
#[derive(Debug, Clone)]
pub struct NewApiToken<'a> {
    pub name: &'a str,
    pub role: Role,
    pub secret_hash: &'a str,
    pub created_at: i64,
    pub created_by: &'a str,
    pub expires_at: Option<i64>,
}

const COLUMNS: &str = "id, name, role, created_at, created_by, last_used_at, expires_at";

fn token_from_row(row: &Row<'_>) -> rusqlite::Result<ApiToken> {
    let role: String = row.get(2)?;
    Ok(ApiToken {
        id: row.get(0)?,
        name: row.get(1)?,
        // The table only allows known roles.
        role: Role::parse(&role).unwrap_or(Role::RaceControl),
        created_at: row.get(3)?,
        created_by: row.get(4)?,
        last_used_at: row.get(5)?,
        expires_at: row.get(6)?,
    })
}

impl Database {
    /// Stores a new token.
    pub fn create_api_token(&mut self, new: &NewApiToken<'_>) -> Result<ApiToken, DbError> {
        self.conn().execute(
            "INSERT INTO api_tokens (name, role, secret_hash, created_at, created_by, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                new.name,
                new.role.as_str(),
                new.secret_hash,
                new.created_at,
                new.created_by,
                new.expires_at
            ],
        )?;
        Ok(ApiToken {
            id: self.conn().last_insert_rowid(),
            name: new.name.to_owned(),
            role: new.role,
            created_at: new.created_at,
            created_by: new.created_by.to_owned(),
            last_used_at: None,
            expires_at: new.expires_at,
        })
    }

    /// Every token, the newest first; expired ones too.
    pub fn api_tokens(&self) -> Result<Vec<ApiToken>, DbError> {
        let mut statement = self.conn().prepare(&format!(
            "SELECT {COLUMNS} FROM api_tokens ORDER BY created_at DESC, id DESC"
        ))?;
        let tokens = statement
            .query_map([], token_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(tokens)
    }

    /// The token whose secret has the hash `secret_hash`, if it has not
    /// expired at `now`.
    pub fn api_token_by_hash(
        &self,
        secret_hash: &str,
        now: i64,
    ) -> Result<Option<ApiToken>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM api_tokens
                     WHERE secret_hash = ?1 AND (expires_at IS NULL OR expires_at > ?2)"
                ),
                params![secret_hash, now],
                token_from_row,
            )
            .optional()?)
    }

    /// Notes that a token was used at `now`.
    pub fn touch_api_token(&mut self, id: i64, now: i64) -> Result<(), DbError> {
        self.conn().execute(
            "UPDATE api_tokens SET last_used_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        Ok(())
    }

    /// Deletes a token, so it no longer counts. Whether there was one.
    pub fn delete_api_token(&mut self, id: i64) -> Result<bool, DbError> {
        Ok(self
            .conn()
            .execute("DELETE FROM api_tokens WHERE id = ?1", [id])?
            > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new<'a>(
        name: &'a str,
        hash: &'a str,
        created_at: i64,
        expires_at: Option<i64>,
    ) -> NewApiToken<'a> {
        NewApiToken {
            name,
            role: Role::RaceControl,
            secret_hash: hash,
            created_at,
            created_by: "Anna",
            expires_at,
        }
    }

    #[test]
    fn tokens_are_stored_and_listed_newest_first() {
        let mut db = Database::open_in_memory().unwrap();
        let timing = db
            .create_api_token(&new("Timing board", "h1", 100, None))
            .unwrap();
        let overlay = db
            .create_api_token(&NewApiToken {
                role: Role::Admin,
                ..new("Overlay", "h2", 200, Some(900))
            })
            .unwrap();
        assert_eq!(
            timing,
            ApiToken {
                id: timing.id,
                name: "Timing board".into(),
                role: Role::RaceControl,
                created_at: 100,
                created_by: "Anna".into(),
                last_used_at: None,
                expires_at: None,
            }
        );
        assert_eq!(overlay.role, Role::Admin);
        assert_eq!(db.api_tokens().unwrap(), vec![overlay, timing]);
    }

    #[test]
    fn only_the_hash_of_the_secret_is_kept() {
        let mut db = Database::open_in_memory().unwrap();
        db.create_api_token(&new("Board", "the-hash", 100, None))
            .unwrap();
        let stored: String = db
            .conn()
            .query_row("SELECT secret_hash FROM api_tokens", [], |row| row.get(0))
            .unwrap();
        assert_eq!(stored, "the-hash");
        assert!(db.api_token_by_hash("the-hash", 100).unwrap().is_some());
        assert_eq!(db.api_token_by_hash("other", 100).unwrap(), None);
    }

    #[test]
    fn a_token_counts_until_it_expires() {
        let mut db = Database::open_in_memory().unwrap();
        db.create_api_token(&new("Short", "h", 100, Some(200)))
            .unwrap();
        db.create_api_token(&new("Long", "never", 100, None))
            .unwrap();
        assert!(db.api_token_by_hash("h", 199).unwrap().is_some());
        assert_eq!(db.api_token_by_hash("h", 200).unwrap(), None);
        assert!(db.api_token_by_hash("never", i64::MAX).unwrap().is_some());
        // Expired tokens stay listed until they are deleted.
        assert_eq!(db.api_tokens().unwrap().len(), 2);
    }

    #[test]
    fn use_is_noted() {
        let mut db = Database::open_in_memory().unwrap();
        let token = db.create_api_token(&new("Board", "h", 100, None)).unwrap();
        db.touch_api_token(token.id, 150).unwrap();
        assert_eq!(
            db.api_token_by_hash("h", 160)
                .unwrap()
                .unwrap()
                .last_used_at,
            Some(150)
        );
    }

    #[test]
    fn a_deleted_token_no_longer_counts() {
        let mut db = Database::open_in_memory().unwrap();
        let token = db.create_api_token(&new("Board", "h", 100, None)).unwrap();
        assert!(db.delete_api_token(token.id).unwrap());
        assert!(!db.delete_api_token(token.id).unwrap());
        assert_eq!(db.api_token_by_hash("h", 100).unwrap(), None);
        assert!(db.api_tokens().unwrap().is_empty());
    }

    #[test]
    fn secrets_are_unique() {
        let mut db = Database::open_in_memory().unwrap();
        db.create_api_token(&new("A", "h", 100, None)).unwrap();
        assert!(db.create_api_token(&new("B", "h", 100, None)).is_err());
    }
}
