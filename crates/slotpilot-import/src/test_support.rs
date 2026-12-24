//! What several tests build their models with. All names are made up.

use std::path::Path;

use rusqlite::types::Value;

#[cfg(test)]
use crate::key::KeyMaker;
#[cfg(test)]
use crate::model::*;
#[cfg(test)]
use crate::suggest::Suggestion;
use crate::time::LocalDate;
#[cfg(test)]
use crate::time::LocalDateTime;

/// A model with these names listed and nothing else.
#[cfg(test)]
pub(crate) fn with_names(names: &[&str]) -> Model {
    let name = |name: &&str| Name {
        key: KeyMaker::new("name").text(name).finish(),
        name: (*name).to_owned(),
        full_name: None,
        short_name: None,
        spoken_name: None,
        listed: true,
        starts: 0,
        laps: 0,
        days: None,
        suggestion: Suggestion::default(),
    };
    Model {
        names: names.iter().map(name).collect(),
        ..Model::default()
    }
}

/// A race of these names on a day like `20200131`.
#[cfg(test)]
pub(crate) fn race(day: &str, names: &[&str]) -> Race {
    let at = LocalDateTime::new(LocalDate::from_digits(day).unwrap(), 0).unwrap();
    let key = KeyMaker::new("test").finish();
    let entry = |name: &&str| Entry {
        key: key.clone(),
        kind: RunKind::Race,
        name: Some((*name).to_owned()),
        car: None,
        lane: None,
        place: None,
        laps: 10,
        corrected_laps: None,
        total_ms: None,
        best_ms: None,
        stint: None,
    };
    Race {
        key: key.clone(),
        track: None,
        started_at: at,
        start_is: StartIs::Estimated,
        ended_at: at,
        entries: names.iter().map(entry).collect(),
    }
}

/// A value of a made-up table, for either kind of file.
#[derive(Debug, Clone)]
pub(crate) enum Cell {
    Nothing,
    Int(i64),
    /// Written in Windows-1252.
    Text(String),
    /// As `20200131`.
    Date(String),
    /// As `184111`.
    Time(String),
    Blob(String),
}

/// A made-up table. A column is of the kind of its first cell with
/// something in it.
#[derive(Debug, Clone)]
pub(crate) struct Table {
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// Text in Windows-1252, as far as the tests need it.
pub(crate) fn windows_1252(text: &str) -> Vec<u8> {
    let byte = |c: char| u8::try_from(u32::from(c)).expect("a letter of Latin 1");
    text.chars().map(byte).collect()
}

/// Writes tables into an SQLite file the way the other program does: texts
/// in Windows-1252 in a file that claims UTF-8.
pub(crate) fn sqlite_file(path: &Path, tables: &[&Table]) {
    let quoted = |name: &String| format!("\"{name}\"");
    let mut connection = rusqlite::Connection::open(path).unwrap();
    let transaction = connection.transaction().unwrap();
    for table in tables {
        let columns: Vec<_> = table.columns.iter().map(quoted).collect();
        let sql = format!("CREATE TABLE \"{}\" ({})", table.name, columns.join(", "));
        transaction.execute(&sql, []).unwrap();
        let places = vec!["?"; columns.len()].join(", ");
        for row in &table.rows {
            // A blob cast to text keeps its bytes.
            let places = places.replace('?', "iif(typeof(?) = 'blob', CAST(? AS TEXT), ?)");
            let values = row.iter().flat_map(|cell| {
                let value: Value = match cell {
                    Cell::Nothing => Value::Null,
                    Cell::Int(n) => Value::Integer(*n),
                    Cell::Text(t) | Cell::Date(t) | Cell::Time(t) | Cell::Blob(t) => {
                        Value::Blob(windows_1252(t))
                    }
                };
                [value.clone(), value.clone(), value]
            });
            let sql = format!("INSERT INTO \"{}\" VALUES ({places})", table.name);
            transaction
                .execute(&sql, rusqlite::params_from_iter(values))
                .unwrap();
        }
    }
    transaction.commit().unwrap();
}

/// Bytes of a long text that stand in the record itself.
const LEADER: usize = 40;

/// Writes a table as a Paradox file and the file with its long texts.
pub(crate) fn paradox_files(table: &Table) -> (Vec<u8>, Vec<u8>) {
    let mut texts = LongTexts::default();
    let kinds: Vec<(u8, usize)> = (0..table.columns.len())
        .map(|c| {
            let mut cells = table.rows.iter().map(|row| &row[c]);
            match cells.find(|cell| !matches!(cell, Cell::Nothing)) {
                Some(Cell::Int(_)) => (0x04, 4),
                Some(Cell::Date(_)) => (0x02, 4),
                Some(Cell::Time(_)) => (0x14, 4),
                Some(Cell::Blob(_)) => (0x0c, LEADER + 10),
                Some(Cell::Text(_)) | Some(Cell::Nothing) | None => (0x01, 60),
            }
        })
        .collect();
    let record_size: usize = kinds.iter().map(|(_, size)| size).sum();
    let header_size = 2048;
    let per_block = (2048 - 6) / record_size;
    let mut header = vec![0; 0x78];
    header[0..2].copy_from_slice(&u16::try_from(record_size).unwrap().to_le_bytes());
    header[2..4].copy_from_slice(&u16::try_from(header_size).unwrap().to_le_bytes());
    header[4] = 2;
    header[5] = 2;
    // The number of records is out of date, as it can be in real files.
    header[6..10].copy_from_slice(&99_999_u32.to_le_bytes());
    header[0x0e] = 1;
    header[0x21..0x23].copy_from_slice(&u16::try_from(kinds.len()).unwrap().to_le_bytes());
    header[0x25..0x29].copy_from_slice(&0xff00_ff00_u32.to_le_bytes());
    header[0x39] = 12;
    for (kind, size) in &kinds {
        header.extend([*kind, u8::try_from(*size).unwrap()]);
    }
    header.resize(header.len() + 4 + 4 * kinds.len(), 0xee);
    header.extend(b"table.db");
    header.resize(header.len() + 261 - 8, 0);
    for name in &table.columns {
        header.extend(name.as_bytes());
        header.push(0);
    }
    assert!(header.len() <= header_size);
    header.resize(header_size, 0);

    let mut file = header;
    let blocks: Vec<_> = table.rows.chunks(per_block).collect();
    for (b, rows) in blocks.iter().enumerate() {
        let next = if b + 1 < blocks.len() { b + 2 } else { 0 };
        let mut block = u16::try_from(next).unwrap().to_le_bytes().to_vec();
        block.extend(u16::try_from(b).unwrap().to_le_bytes());
        block.extend(
            i16::try_from((rows.len() - 1) * record_size)
                .unwrap()
                .to_le_bytes(),
        );
        for row in *rows {
            for (cell, (kind, size)) in row.iter().zip(&kinds) {
                let mut bytes = match cell {
                    Cell::Nothing => Vec::new(),
                    Cell::Int(n) => number(*n),
                    Cell::Date(date) => number(LocalDate::from_digits(date).unwrap().day_number()),
                    Cell::Time(time) => {
                        let ms = crate::time::time_from_digits(time).unwrap();
                        // This format keeps parts of a second.
                        number(i64::from(ms) + 208)
                    }
                    Cell::Text(text) => windows_1252(text),
                    Cell::Blob(text) => texts.add(&windows_1252(text)),
                };
                assert!(bytes.len() <= *size, "{kind}: {cell:?}");
                bytes.resize(*size, 0);
                block.extend(bytes);
            }
        }
        block.resize(2048, 0);
        file.extend(block);
    }
    if blocks.is_empty() {
        file[0x0e] = 0;
    }
    (file, texts.finish())
}

/// Big-endian with the sign bit turned.
fn number(n: i64) -> Vec<u8> {
    let n = i32::try_from(n).unwrap();
    n.cast_unsigned()
        .wrapping_add(1 << 31)
        .to_be_bytes()
        .to_vec()
}

/// The file with long texts: short ones share blocks, others have their own.
#[derive(Default)]
struct LongTexts {
    blocks: Vec<u8>,
    shared: Vec<u8>,
    texts: usize,
}

const SHARED: usize = 4096;

impl LongTexts {
    /// Adds a text; returns what the record holds of it.
    fn add(&mut self, text: &[u8]) -> Vec<u8> {
        let mut field = text[..text.len().min(LEADER)].to_vec();
        field.resize(LEADER, 0);
        let length = u32::try_from(text.len()).unwrap().to_le_bytes();
        let mut place = 0;
        if text.len() > 1500 {
            self.close();
            let at = SHARED + self.blocks.len();
            self.blocks.extend([2, 0, 0]);
            self.blocks.extend(length);
            self.blocks.extend([7, 0]);
            self.blocks.extend(text);
            self.blocks
                .resize(self.blocks.len().next_multiple_of(SHARED), 0);
            place = u32::try_from(at).unwrap() | 0xff;
        } else if text.len() > LEADER {
            let needed = text.len().next_multiple_of(16);
            if self.texts == 64 || self.shared.len() + needed > SHARED {
                self.close();
            }
            if self.shared.is_empty() {
                self.shared.push(3);
                self.shared.resize(336, 0);
            }
            let at = self.shared.len();
            let entry = 12 + 5 * self.texts;
            self.shared[entry] = u8::try_from(at / 16).unwrap();
            self.shared[entry + 1] = u8::try_from(needed / 16).unwrap();
            self.shared[entry + 2] = 7;
            self.shared[entry + 4] = u8::try_from(text.len() - (needed - 16)).unwrap();
            self.shared.extend(text);
            self.shared.resize(at + needed, 0);
            place = u32::try_from(SHARED + self.blocks.len() + self.texts).unwrap();
            self.texts += 1;
        }
        field.extend(place.to_le_bytes());
        field.extend(length);
        field.extend([7, 0]);
        field
    }

    fn close(&mut self) {
        if !self.shared.is_empty() {
            self.shared.resize(SHARED, 0);
            self.blocks.append(&mut self.shared);
        }
        self.texts = 0;
    }

    fn finish(mut self) -> Vec<u8> {
        self.close();
        let mut file = vec![0; SHARED];
        file.append(&mut self.blocks);
        file
    }
}
