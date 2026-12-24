//! Rows of a table, whatever kind of file it is in: what the readers of
//! database files give and the formats put together.

use crate::error::ImportError;
use crate::text::{clean_name, decode};
use crate::time::{LocalDate, time_from_digits};

/// The most rows a table may have.
pub(crate) const MOST_ROWS: usize = 2_000_000;

/// The largest single value, such as the XML of a race day.
pub(crate) const LARGEST_VALUE: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    /// Empty, or a column this table does not have.
    Nothing,
    /// There is something, but it cannot be read.
    Unreadable,
    Int(i64),
    Bytes(Vec<u8>),
    Date(LocalDate),
    /// Milliseconds since midnight.
    Time(u32),
}

/// One row: the columns asked for, in that order.
pub(crate) struct Row<'a> {
    pub columns: &'a [&'a str],
    pub values: Vec<Value>,
}

impl Row<'_> {
    fn value(&self, column: &str) -> &Value {
        let index = self.columns.iter().position(|c| *c == column);
        debug_assert!(index.is_some(), "column {column} was not asked for");
        index
            .and_then(|i| self.values.get(i))
            .unwrap_or(&Value::Nothing)
    }

    pub fn int(&self, column: &str) -> Option<i64> {
        match self.value(column) {
            Value::Int(n) => Some(*n),
            Value::Bytes(bytes) => std::str::from_utf8(bytes).ok()?.trim().parse().ok(),
            _ => None,
        }
    }

    /// A number that is not negative.
    pub fn count(&self, column: &str) -> Option<u32> {
        self.int(column)?.try_into().ok()
    }

    pub fn text(&self, column: &str) -> Option<String> {
        match self.value(column) {
            Value::Bytes(bytes) if !bytes.is_empty() => Some(decode(bytes)),
            Value::Int(n) => Some(n.to_string()),
            _ => None,
        }
    }

    /// A name without the space around it, if there is one.
    pub fn name(&self, column: &str) -> Option<String> {
        Some(clean_name(&self.text(column)?)).filter(|name| !name.is_empty())
    }

    pub fn date(&self, column: &str) -> Option<LocalDate> {
        match self.value(column) {
            Value::Date(date) => Some(*date),
            _ => LocalDate::from_digits(self.text(column)?.trim()),
        }
    }

    pub fn time(&self, column: &str) -> Option<u32> {
        match self.value(column) {
            Value::Time(ms) => Some(*ms),
            _ => time_from_digits(self.text(column)?.trim()),
        }
    }

    pub fn is_unreadable(&self, column: &str) -> bool {
        *self.value(column) == Value::Unreadable
    }
}

/// The tables of a source.
pub(crate) trait Tables {
    /// Calls `each` with every row of `table`, one at a time, so memory
    /// stays bounded. Names are compared without case; a column the table
    /// lacks is [`Value::Nothing`]. `false` if there is no such table.
    fn rows(
        &self,
        table: &str,
        columns: &[&str],
        each: &mut dyn FnMut(&Row),
    ) -> Result<bool, ImportError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_times_come_as_text_or_values() {
        let day = LocalDate::new(2014, 5, 17);
        let row = |values| Row {
            columns: &["d", "t"],
            values,
        };
        let text = row(vec![
            Value::Bytes(b"20140517".to_vec()),
            Value::Bytes(b"000001".to_vec()),
        ]);
        let values = row(vec![Value::Date(day.unwrap()), Value::Time(1000)]);
        for row in [text, values] {
            assert_eq!(row.date("d"), day);
            assert_eq!(row.time("t"), Some(1000));
        }
    }

    #[test]
    fn numbers_that_do_not_fit_are_none() {
        let row = Row {
            columns: &["a", "b", "c", "d"],
            values: vec![
                Value::Int(-1),
                Value::Int(i64::MAX),
                Value::Bytes(b" 12 ".to_vec()),
                Value::Bytes(b"".to_vec()),
            ],
        };
        assert_eq!(row.count("a"), None);
        assert_eq!(row.count("b"), None);
        assert_eq!(row.count("c"), Some(12));
        assert_eq!(row.count("d"), None);
        assert_eq!(row.name("d"), None);
    }
}
