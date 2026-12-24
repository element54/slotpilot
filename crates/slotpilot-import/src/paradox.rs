//! Reads tables from Paradox files: `.DB` with the rows, `.MB` beside it
//! with long texts.
//!
//! Layout, as far as it is used here (numbers little-endian unless said):
//!
//! - `.DB`: a header (record size, header size, file type, block size in
//!   KB, first block, number of fields, encryption, version), then the type
//!   and size of each field, the table's name and the fields' names. Blocks
//!   follow, chained by number: next, previous, offset of the last record,
//!   then the records. The number of records in the header can be out of
//!   date, so the chain counts.
//! - Values in records are big-endian with the sign bit turned, all zero for
//!   nothing.
//! - A long text has its beginning in the record and, at its end, where it
//!   stands in the `.MB`: in blocks of its own (type 2) or as one of up to
//!   64 in a shared block (type 3).
//!
//! Files are read piece by piece; every number from the file is checked
//! before it is used.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use crate::error::ImportError;
use crate::table::{LARGEST_VALUE, MOST_ROWS, Row, Value};
use crate::time::LocalDate;

/// The start of the header, up to the fields.
const HEADER: usize = 0x78;

/// What stands for "encrypted elsewhere" in newer versions, whether the
/// table is encrypted or not.
const NEW_ENCRYPTION: u32 = 0xff00_ff00;

/// A long text's place: offset, length and a number for its version.
const BLOB_PLACE: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Date,
    Time,
    Int,
    Bool,
    Blob,
    /// Kinds that need no reading here.
    Other,
}

#[derive(Debug)]
struct Field {
    name: String,
    kind: Kind,
    at: usize,
    size: usize,
}

/// A table with its long texts, if their file is there.
#[derive(Debug)]
pub(crate) struct ParadoxTable {
    file: File,
    name: String,
    blobs: Option<File>,
    fields: Vec<Field>,
    record_size: usize,
    header_size: u64,
    block_size: usize,
    first_block: u16,
}

impl ParadoxTable {
    /// Opens the table kept at `path`; `name` is what the file was called.
    pub fn open(path: &Path, blobs: Option<&Path>, name: &str) -> Result<Self, ImportError> {
        let damaged = |reason: &str| ImportError::damaged(name, reason);
        let mut file = File::open(path)?;
        let mut start = [0; HEADER];
        let length = file.metadata()?.len();
        read_at(&mut file, 0, &mut start).map_err(|_| damaged("its header is cut off"))?;
        let record_size = usize::from(u16_at(&start, 0));
        let header_size = usize::from(u16_at(&start, 2));
        let (kind, block_kb, version) = (start[4], start[5], start[0x39]);
        // 0 and 2 are tables with and without a key; others are indexes.
        if !matches!(kind, 0 | 2) || !(1..=32).contains(&block_kb) || !(3..=12).contains(&version) {
            return Err(damaged("it is no Paradox table"));
        }
        let encrypted = match u32_at(&start, 0x25) {
            NEW_ENCRYPTION => u32_at(&start, 0x5c) != 0,
            key => key != 0,
        };
        if encrypted {
            return Err(ImportError::Encrypted {
                file: name.to_owned(),
            });
        }
        if header_size < HEADER || header_size as u64 > length {
            return Err(damaged("its header is cut off"));
        }
        let mut header = vec![0; header_size];
        read_at(&mut file, 0, &mut header)?;
        let fields = fields(&header, version, usize::from(u16_at(&start, 0x21)))
            .ok_or_else(|| damaged("its fields cannot be read"))?;
        let used: usize = fields.iter().map(|f| f.size).sum();
        let block_size = usize::from(block_kb) * 1024;
        if used != record_size || record_size == 0 || record_size > block_size - 6 {
            return Err(damaged("its fields do not fit its records"));
        }
        Ok(Self {
            file,
            name: name.to_owned(),
            blobs: blobs.map(File::open).transpose()?,
            fields,
            record_size,
            header_size: header_size as u64,
            block_size,
            first_block: u16_at(&start, 0x0e),
        })
    }

    fn field(&self, column: &str) -> Option<&Field> {
        self.fields
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(column))
    }

    /// Calls `each` with every row, block after block.
    pub fn rows(
        &mut self,
        columns: &[&str],
        each: &mut dyn FnMut(&Row),
    ) -> Result<(), ImportError> {
        // Where each column is in a record.
        let wanted: Vec<_> = columns
            .iter()
            .map(|c| self.field(c).map(|f| (f.kind, f.at, f.size)))
            .collect();
        let mut block = vec![0; self.block_size];
        let mut seen = vec![false; usize::from(u16::MAX) + 1];
        let mut number = self.first_block;
        let mut count = 0;
        while number != 0 {
            if std::mem::replace(&mut seen[usize::from(number)], true) {
                return Err(self.damaged("its blocks go in circles"));
            }
            let at = self.header_size + (u64::from(number) - 1) * self.block_size as u64;
            let length = read_up_to(&mut self.file, at, &mut block)?;
            if length < 6 {
                return Err(self.damaged("a block is missing"));
            }
            // Negative: a block without records.
            let last = i16::from_le_bytes([block[4], block[5]]);
            let records = match usize::try_from(last) {
                Ok(last) if last.is_multiple_of(self.record_size) => last / self.record_size + 1,
                Ok(_) => return Err(self.damaged("a block does not hold whole records")),
                Err(_) => 0,
            };
            if 6 + records * self.record_size > length {
                return Err(self.damaged("a block is cut off"));
            }
            count += records;
            if count > MOST_ROWS {
                return Err(ImportError::TooLarge {
                    what: format!("rows of {}", self.name),
                });
            }
            for record in block[6..].chunks_exact(self.record_size).take(records) {
                let mut values = Vec::with_capacity(wanted.len());
                for field in &wanted {
                    values.push(match *field {
                        None => Value::Nothing,
                        Some((Kind::Blob, at, size)) => {
                            blob(&mut self.blobs, &record[at..at + size])?
                        }
                        Some((kind, at, size)) => value(kind, &record[at..at + size]),
                    });
                }
                each(&Row { columns, values });
            }
            number = u16::from_le_bytes([block[0], block[1]]);
        }
        Ok(())
    }

    fn damaged(&self, reason: &str) -> ImportError {
        ImportError::damaged(&self.name, reason)
    }
}

/// Reads types, sizes and names of the fields from a whole header.
fn fields(header: &[u8], version: u8, count: usize) -> Option<Vec<Field>> {
    if !(1..=255).contains(&count) {
        return None;
    }
    let start = if version > 4 { 0x78 } else { 0x58 };
    let kinds = header.get(start..start + 2 * count)?;
    // Then a pointer to the table's name and one for each field, and the
    // table's name in a place of fixed size.
    let name_size = if version >= 12 { 261 } else { 79 };
    let mut names = header.get(start + 2 * count + 4 + 4 * count + name_size..)?;
    let mut at = 0;
    let mut fields = Vec::with_capacity(count);
    for &[code, digits] in kinds.as_chunks::<2>().0 {
        let end = names.iter().position(|&b| b == 0)?;
        let name = crate::text::decode(&names[..end]);
        names = &names[end + 1..];
        // Packed decimals state their digits; they always take 17 bytes.
        let size = if code == 0x17 {
            17
        } else {
            usize::from(digits)
        };
        let kind = match (code, size) {
            (0x01, 1..) => Kind::Text,
            (0x02, 4) => Kind::Date,
            (0x14, 4) => Kind::Time,
            (0x03, 2) | (0x04 | 0x16, 4) => Kind::Int,
            (0x09, 1) => Kind::Bool,
            (0x0c, BLOB_PLACE..) => Kind::Blob,
            (0x05 | 0x06 | 0x15, 8) | (0x0d..=0x10, BLOB_PLACE..) | (0x17 | 0x18, 1..) => {
                Kind::Other
            }
            _ => return None,
        };
        fields.push(Field {
            name,
            kind,
            at,
            size,
        });
        at += size;
    }
    Some(fields)
}

fn value(kind: Kind, bytes: &[u8]) -> Value {
    let number = || {
        if bytes.iter().all(|&b| b == 0) {
            return None;
        }
        let negative = bytes[0] & 0x80 == 0;
        let first = i64::from(bytes[0] ^ 0x80) - if negative { 256 } else { 0 };
        Some(
            bytes[1..]
                .iter()
                .fold(first, |n, &b| n * 256 + i64::from(b)),
        )
    };
    match kind {
        Kind::Text => {
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            match &bytes[..end] {
                [] => Value::Nothing,
                text => Value::Bytes(text.to_vec()),
            }
        }
        Kind::Int => number().map_or(Value::Nothing, Value::Int),
        Kind::Bool => match bytes[0] {
            0 => Value::Nothing,
            b => Value::Int(i64::from(b & 1)),
        },
        Kind::Date => number().map_or(Value::Nothing, |n| {
            LocalDate::from_day_number(n).map_or(Value::Unreadable, Value::Date)
        }),
        Kind::Time => number().map_or(Value::Nothing, |n| match u32::try_from(n) {
            Ok(ms) if ms < 86_400_000 => Value::Time(ms),
            _ => Value::Unreadable,
        }),
        Kind::Blob | Kind::Other => Value::Unreadable,
    }
}

/// A long text, from what the record holds of it.
fn blob(blobs: &mut Option<File>, field: &[u8]) -> Result<Value, ImportError> {
    let (beginning, place) = field.split_at(field.len() - BLOB_PLACE);
    let at = u32_at(place, 0);
    let length = u32_at(place, 4) as usize;
    if length == 0 {
        return Ok(Value::Nothing);
    }
    if length <= beginning.len() {
        return Ok(Value::Bytes(beginning[..length].to_vec()));
    }
    let Some(file) = blobs else {
        return Ok(Value::Unreadable);
    };
    if length > LARGEST_VALUE {
        return Ok(Value::Unreadable);
    }
    let block = u64::from(at & !0xff);
    let entry = (at & 0xff) as usize;
    let mut head = [0; 9];
    let found = match read_at(file, block, &mut head) {
        Err(error) => Err(error),
        // A block, or several, for this text alone.
        Ok(()) if head[0] == 2 && u32_at(&head, 3) as usize == length => Ok(Some(block + 9)),
        // A shared one with a list of its texts, in units of 16 bytes.
        Ok(()) if head[0] == 3 && entry < 64 => {
            let mut item = [0; 5];
            read_at(file, block + 12 + 5 * entry as u64, &mut item).map(|()| {
                let start = u64::from(item[0]) * 16;
                let size = (usize::from(item[1]) * 16).wrapping_sub(16) + usize::from(item[4]);
                (start != 0 && item[1] != 0 && size == length).then_some(block + start)
            })
        }
        Ok(()) => Ok(None),
    };
    let text = found.and_then(|start| {
        let Some(start) = start else { return Ok(None) };
        let mut text = vec![0; length];
        read_at(file, start, &mut text).map(|()| Some(text))
    });
    match text {
        // The record holds the beginning too, so a wrong place shows.
        Ok(Some(text)) if text.starts_with(beginning) => Ok(Value::Bytes(text)),
        Ok(_) => Ok(Value::Unreadable),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(Value::Unreadable),
        Err(error) => Err(error.into()),
    }
}

fn read_at(file: &mut File, at: u64, into: &mut [u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(at))?;
    file.read_exact(into)
}

/// Reads as much as there is, at most all of `into`; says how much.
fn read_up_to(file: &mut File, at: u64, into: &mut [u8]) -> io::Result<usize> {
    file.seek(SeekFrom::Start(at))?;
    let mut length = 0;
    while length < into.len() {
        match file.read(&mut into[length..])? {
            0 => break,
            n => length += n,
        }
    }
    Ok(length)
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::test_support::{Cell, Table, paradox_files};

    fn table(rows: usize) -> Table {
        let row = |i: usize| {
            vec![
                Cell::Int(i64::try_from(i).unwrap() - 3),
                Cell::Text(format!("Zoë {i}")),
                Cell::Date("20200229".to_owned()),
                Cell::Time("235959".to_owned()),
                // Within the record, in a shared block and in one of its own.
                Cell::Blob("ä".repeat([10, 200, 5000][i % 3])),
            ]
        };
        Table {
            name: "t".to_owned(),
            columns: ["Id", "Name", "Day", "Time", "Text"]
                .map(str::to_owned)
                .into(),
            rows: (0..rows).map(row).collect(),
        }
    }

    const COLUMNS: [&str; 6] = ["ID", "name", "day", "time", "text", "missing"];

    fn read(db: &[u8], mb: Option<&[u8]>) -> Result<Vec<Vec<Value>>, ImportError> {
        let dir = tempfile::tempdir().unwrap();
        let (rows_file, texts) = (dir.path().join("0"), dir.path().join("1"));
        fs::write(&rows_file, db).unwrap();
        if let Some(mb) = mb {
            fs::write(&texts, mb).unwrap();
        }
        let mut rows = Vec::new();
        ParadoxTable::open(&rows_file, mb.map(|_| texts.as_path()), "t.DB")?
            .rows(&COLUMNS, &mut |row| rows.push(row.values.clone()))?;
        Ok(rows)
    }

    #[test]
    fn rows_are_read_over_all_blocks_whatever_the_header_counts() {
        let (db, mb) = paradox_files(&table(100));
        let rows = read(&db, Some(&mb)).unwrap();
        assert_eq!(rows.len(), 100);
        for (i, row) in rows.iter().enumerate() {
            let id = i64::try_from(i).unwrap() - 3;
            assert_eq!(row[0], Value::Int(id));
            assert_eq!(
                row[1],
                Value::Bytes(format!("Zo\u{eb} {i}").chars().map(|c| c as u8).collect())
            );
            assert_eq!(row[2], Value::Date(LocalDate::new(2020, 2, 29).unwrap()));
            assert_eq!(row[3], Value::Time(86_399_208));
            assert_eq!(row[4], Value::Bytes(vec![0xe4; [10, 200, 5000][i % 3]]));
            assert_eq!(row[5], Value::Nothing);
        }
        let (db, mb) = paradox_files(&table(0));
        assert_eq!(read(&db, Some(&mb)).unwrap().len(), 0);
    }

    #[test]
    fn long_texts_without_their_file_are_unreadable() {
        let (db, _) = paradox_files(&table(3));
        let rows = read(&db, None).unwrap();
        assert_eq!(rows[0][4], Value::Bytes(vec![0xe4; 10]));
        assert_eq!(rows[1][4], Value::Unreadable);
        assert_eq!(rows[2][4], Value::Unreadable);
    }

    #[test]
    fn blocks_in_circles_and_encrypted_tables_are_refused() {
        let (good, mb) = paradox_files(&table(100));
        let mut circle = good.clone();
        // The second block names the first as its next.
        circle[2048 + 2048] = 1;
        assert!(matches!(
            read(&circle, Some(&mb)),
            Err(ImportError::Damaged { .. })
        ));
        for at in [0x25, 0x5c] {
            let mut encrypted = good.clone();
            encrypted[at] = 0x17;
            assert!(matches!(
                read(&encrypted, Some(&mb)),
                Err(ImportError::Encrypted { .. })
            ));
        }
    }

    #[test]
    fn places_outside_the_file_of_long_texts_are_unreadable() {
        let (good, mb) = paradox_files(&table(2));
        let record = 4 + 60 + 4 + 4 + 50;
        // The place of the long text of the second record.
        let place = 2048 + 6 + 2 * record - BLOB_PLACE;
        for (at, value) in [
            (0, 0xffff_ff00_u32),
            (0, 0x1000_0000),
            (0, 0xff),
            (4, 4_000_000),
            (4, u32::MAX),
        ] {
            let mut bad = good.clone();
            let at = place + at;
            bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
            let rows = read(&bad, Some(&mb)).unwrap();
            assert_eq!(rows[1][4], Value::Unreadable, "{at}: {value:#x}");
            assert_eq!(rows[0][0], Value::Int(-3));
        }
        assert_eq!(
            read(&good, Some(&mb[..4200])).unwrap()[1][4],
            Value::Unreadable
        );
    }

    #[test]
    fn damaged_files_never_panic_or_hang() {
        let (db, mb) = paradox_files(&table(40));
        for at in (0..0x300).chain((0x300..db.len()).step_by(13)) {
            for change in [0x00, 0xff, db[at] ^ 0x01] {
                let mut bad = db.clone();
                bad[at] = change;
                let _ = read(&bad, Some(&mb));
            }
        }
        for at in (0..mb.len()).step_by(11) {
            let mut bad = mb.clone();
            bad[at] ^= 0xff;
            let _ = read(&db, Some(&bad));
        }
        for length in (0..db.len()).step_by(61) {
            // Only what is behind the last record may be missing.
            let rows = read(&db[..length], Some(&mb));
            assert!(rows.is_err() || rows.is_ok_and(|rows| rows.len() == 40));
        }
    }
}
