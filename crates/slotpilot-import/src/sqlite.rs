//! Reads tables from an SQLite file made by another program.
//!
//! The file is untrusted. It is opened as one that never changes, so nothing
//! is written and no journal beside it is played back. Only plain tables are
//! read: a view, a virtual table or a table with computed columns could run
//! code of the file's maker, however limited.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::config::DbConfig;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::limits::Limit;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};

use crate::error::ImportError;
use crate::table::{LARGEST_VALUE, MOST_ROWS, Row, Tables, Value};

const MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// Steps SQLite may take for one table, in thousands. The most rows a table
/// may have need about a fifth of it; a file whose pages point at each other
/// could go on for ever.
const MOST_KILOSTEPS: u64 = 100_000;

/// Whether the file begins like an SQLite file.
pub(crate) fn looks_like_one(path: &Path) -> bool {
    let mut start = [0; 16];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok_and(|()| start == *MAGIC)
}

/// Whether a file beside a database holds changes not yet in it: a rollback
/// journal still in force, or a write-ahead log with something in it.
pub(crate) fn holds_changes(path: &Path) -> bool {
    const JOURNAL: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
    let mut start = [0; 8];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok_and(|()| start == JOURNAL || start[..3] == [0x37, 0x7f, 0x06])
}

pub(crate) struct SqliteFile {
    connection: Connection,
    name: String,
    steps: Arc<AtomicU64>,
}

impl SqliteFile {
    /// Opens the file kept at `path`; `name` is what it was called.
    pub fn open(path: &Path, name: &str) -> Result<Self, ImportError> {
        if !looks_like_one(path) {
            return Err(ImportError::damaged(name, "it is no SQLite file"));
        }
        let steps = Arc::new(AtomicU64::new(0));
        let connection =
            connect(path, &steps).map_err(|error| ImportError::damaged(name, error))?;
        Ok(Self {
            connection,
            name: name.to_owned(),
            steps,
        })
    }

    /// The table's columns if it is there, by the names the file gives.
    fn columns(&self, table: &str) -> Result<Option<Vec<String>>, ImportError> {
        let damaged = |error: rusqlite::Error| ImportError::damaged(&self.name, error);
        let mut found = self
            .connection
            .prepare("SELECT type, sql FROM sqlite_schema WHERE name = ?1 COLLATE NOCASE")
            .map_err(damaged)?;
        let mut rows = found.query([table]).map_err(damaged)?;
        let Some(row) = rows.next().map_err(damaged)? else {
            return Ok(None);
        };
        let kind: String = row.get(0).map_err(damaged)?;
        let sql: String = row.get(1).unwrap_or_default();
        let plain = sql
            .split_whitespace()
            .nth(1)
            .is_some_and(|word| word.eq_ignore_ascii_case("TABLE"));
        if kind != "table" || !plain || rows.next().map_err(damaged)?.is_some() {
            return Err(ImportError::damaged(
                &self.name,
                format!("{table} is no plain table"),
            ));
        }
        let mut info = self
            .connection
            .prepare("SELECT name, hidden FROM pragma_table_xinfo(?1)")
            .map_err(damaged)?;
        let columns = info
            .query_map([table], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(damaged)?;
        if columns.iter().any(|(_, hidden)| *hidden != 0) {
            return Err(ImportError::damaged(
                &self.name,
                format!("{table} has computed columns"),
            ));
        }
        Ok(Some(columns.into_iter().map(|(name, _)| name).collect()))
    }
}

fn connect(path: &Path, steps: &Arc<AtomicU64>) -> rusqlite::Result<Connection> {
    let path =
        std::path::absolute(path).map_err(|_| rusqlite::Error::InvalidPath(path.to_owned()))?;
    let mut connection = Connection::open_with_flags(
        uri(path.as_os_str().as_encoded_bytes(), cfg!(windows)),
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    for (setting, on) in [
        (DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true),
        (DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false),
    ] {
        connection.set_db_config(setting, on)?;
    }
    let largest = i32::try_from(LARGEST_VALUE).unwrap_or(i32::MAX);
    connection.set_limit(Limit::SQLITE_LIMIT_LENGTH, largest)?;
    connection.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    connection.set_limit(Limit::SQLITE_LIMIT_COLUMN, 200)?;
    connection.pragma_update(None, "cell_size_check", true)?;
    connection.pragma_update(None, "mmap_size", 0)?;
    let count = Arc::clone(steps);
    connection.progress_handler(
        1000,
        Some(move || count.fetch_add(1, Ordering::Relaxed) >= MOST_KILOSTEPS),
    )?;
    // From here on nothing but reading.
    connection.authorizer(Some(|context: AuthContext<'_>| match context.action {
        AuthAction::Select
        | AuthAction::Read { .. }
        | AuthAction::Pragma {
            pragma_name: "table_xinfo",
            ..
        } => Authorization::Allow,
        _ => Authorization::Deny,
    }))?;
    Ok(connection)
}

/// The path as a URI that tells SQLite the file never changes: it takes no
/// locks and looks for no journal. A URI has no relative paths, so `path`
/// is an absolute one, of Windows or not.
fn uri(path: &[u8], windows: bool) -> String {
    let mut uri = String::from("file://");
    if windows && !path.starts_with(b"\\") {
        // `C:\…`, which SQLite takes as `/C:/…`.
        uri.push('/');
    }
    for &byte in path {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' => {
                uri.push(char::from(byte));
            }
            b'\\' if windows => uri.push('/'),
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri + "?immutable=1"
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

impl Tables for SqliteFile {
    fn rows(
        &self,
        table: &str,
        columns: &[&str],
        each: &mut dyn FnMut(&Row),
    ) -> Result<bool, ImportError> {
        self.steps.store(0, Ordering::Relaxed);
        let Some(there) = self.columns(table)? else {
            return Ok(false);
        };
        let damaged = |error: rusqlite::Error| ImportError::damaged(&self.name, error);
        let wanted: Vec<String> = columns
            .iter()
            .map(|column| {
                let name = there.iter().find(|name| name.eq_ignore_ascii_case(column));
                name.map_or_else(|| "NULL".to_owned(), |name| quoted(name))
            })
            .collect();
        let sql = format!("SELECT {} FROM {}", wanted.join(", "), quoted(table));
        let mut statement = self.connection.prepare(&sql).map_err(damaged)?;
        let mut rows = statement.query([]).map_err(damaged)?;
        let mut count = 0;
        while let Some(row) = rows.next().map_err(damaged)? {
            count += 1;
            if count > MOST_ROWS {
                return Err(ImportError::TooLarge {
                    what: format!("rows of {table}"),
                });
            }
            let values = (0..columns.len())
                .map(|i| {
                    Ok(match row.get_ref(i)? {
                        ValueRef::Null => Value::Nothing,
                        ValueRef::Integer(n) => Value::Int(n),
                        ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
                            Value::Bytes(bytes.to_vec())
                        }
                        ValueRef::Real(_) => Value::Unreadable,
                    })
                })
                .collect::<rusqlite::Result<_>>()
                .map_err(damaged)?;
            each(&Row { columns, values });
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn file(sql: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        // Windows allows neither `?` nor a backslash in a name.
        let prefix = if cfg!(windows) {
            "a b%#ü"
        } else {
            "a b%#ü?\\"
        };
        let dir = tempfile::Builder::new().prefix(prefix).tempdir().unwrap();
        let path = dir.path().join("0000");
        Connection::open(&path).unwrap().execute_batch(sql).unwrap();
        (dir, path)
    }

    fn read(path: &Path, columns: &[&str]) -> Result<Option<Vec<Vec<Value>>>, ImportError> {
        let mut rows = Vec::new();
        let there = SqliteFile::open(path, "file")?
            .rows("t", columns, &mut |row| rows.push(row.values.clone()))?;
        Ok(there.then_some(rows))
    }

    #[test]
    fn rows_come_with_the_columns_asked_for() {
        let (_dir, path) = file(
            "CREATE TABLE T (Id INTEGER PRIMARY KEY, \"Na\"\"me\" TEXT, x REAL);
             INSERT INTO T VALUES (1, CAST(X'4afc7267' AS TEXT), 1.5), (2, NULL, NULL);",
        );
        let rows = read(&path, &["id", "na\"me", "missing", "x"])
            .unwrap()
            .unwrap();
        assert_eq!(
            rows,
            [
                vec![
                    Value::Int(1),
                    Value::Bytes(b"J\xfcrg".to_vec()),
                    Value::Nothing,
                    Value::Unreadable
                ],
                vec![
                    Value::Int(2),
                    Value::Nothing,
                    Value::Nothing,
                    Value::Nothing
                ],
            ]
        );
        let (_dir, other) = file("CREATE TABLE other (id)");
        assert_eq!(read(&other, &["id"]).unwrap(), None);
    }

    #[test]
    fn paths_of_every_system_become_uris() {
        for (path, windows, expected) in [
            (
                r"C:\Users\RUNNER~1\a b%#\0000",
                true,
                "/C:/Users/RUNNER%7E1/a%20b%25%23/0000",
            ),
            (r"D:\Jürg\0000", true, "/D:/J%C3%BCrg/0000"),
            (r"\\server\share\0000", true, "//server/share/0000"),
            (r"/home/a\b?/0000", false, "/home/a%5Cb%3F/0000"),
        ] {
            let expected = format!("file://{expected}?immutable=1");
            assert_eq!(uri(path.as_bytes(), windows), expected);
        }
    }

    #[test]
    fn a_path_below_the_working_folder_is_found() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let path = Path::new(dir.path().file_name().unwrap()).join("0000");
        let made = Connection::open(&path).unwrap();
        made.execute_batch("CREATE TABLE t (id)").unwrap();
        drop(made);
        assert_eq!(read(&path, &["id"]).unwrap(), Some(Vec::new()));
    }

    #[test]
    fn what_is_no_plain_table_is_refused() {
        for sql in [
            "CREATE TABLE a (id); CREATE VIEW t AS SELECT id FROM a",
            "CREATE TABLE t (id, twice AS (id * 2))",
            "CREATE TABLE t (id, twice AS (id * 2) STORED)",
            "CREATE VIRTUAL TABLE t USING fts5(id)",
        ] {
            let (_dir, path) = file(sql);
            assert!(
                matches!(read(&path, &["id"]), Err(ImportError::Damaged { .. })),
                "{sql}"
            );
        }
    }

    #[test]
    fn nothing_but_reading_is_allowed() {
        let (_dir, path) = file(
            "CREATE TABLE t (id); CREATE TABLE log (id);
             CREATE TRIGGER x AFTER INSERT ON t BEGIN INSERT INTO log VALUES (1); END;",
        );
        let before = fs::read(&path).unwrap();
        let open = SqliteFile::open(&path, "file").unwrap();
        for sql in [
            "INSERT INTO t VALUES (1)",
            "ATTACH ':memory:' AS other",
            "PRAGMA writable_schema = 1",
            "SELECT load_extension('x')",
            "SELECT randomblob(1000)",
        ] {
            assert!(open.connection.execute_batch(sql).is_err(), "{sql}");
        }
        drop(open);
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_value_too_large_is_an_error() {
        let (_dir, path) = file("CREATE TABLE t (id); INSERT INTO t VALUES (zeroblob(5000000))");
        assert!(read(&path, &["id"]).is_err());
    }

    #[test]
    fn journals_in_force_are_told_from_empty_ones() {
        let (dir, _) = file("");
        let holds = |bytes: &[u8]| {
            let path = dir.path().join("j");
            fs::write(&path, bytes).unwrap();
            holds_changes(&path)
        };
        assert!(!holds(b""));
        assert!(!holds(&[0; 512]));
        assert!(holds(b"\xd9\xd5\x05\xf9\x20\xa1\x63\xd7\0\0\0\x01"));
        assert!(holds(b"\x37\x7f\x06\x82\0\0\0\0"));
        assert!(holds(b"\x37\x7f\x06\x83\0\0\0\0"));
    }

    #[test]
    fn a_damaged_file_is_an_error_or_fewer_rows_never_a_panic() {
        let (dir, path) = file(
            "PRAGMA page_size = 512;
             CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200)
             INSERT INTO t SELECT i, 'name of row ' || i FROM n;",
        );
        let good = fs::read(&path).unwrap();
        assert_eq!(read(&path, &["id", "name"]).unwrap().unwrap().len(), 200);
        let bad = dir.path().join("bad");
        for at in (0..good.len()).step_by(7) {
            for change in [0x00, 0xff, good[at] ^ 0x01] {
                let mut bytes = good.clone();
                bytes[at] = change;
                fs::write(&bad, bytes).unwrap();
                let _ = read(&bad, &["id", "name"]);
            }
        }
        for length in (0..good.len()).step_by(97) {
            fs::write(&bad, &good[..length]).unwrap();
            let _ = read(&bad, &["id", "name"]);
        }
    }
}
