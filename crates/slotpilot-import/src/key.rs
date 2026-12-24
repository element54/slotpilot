//! Keys that say an object read today is one read before: worked out from
//! what the object is, never from the ids of the source, which differ between
//! the states and formats of the same program.

use std::collections::{HashMap, HashSet};
use std::fmt;

use sha2::{Digest, Sha256};

use crate::time::LocalDateTime;

/// The key of an object: the same in every format of the same program and in
/// every later export, as long as what makes the object stays the same.
///
/// The way keys are made must not change once imports are stored by them;
/// `keys_stay_as_they_are` in the tests holds them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key(String);

impl Key {
    /// 32 hexadecimal digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The key `text` is, if it is one.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        (text.len() == 32 && text.bytes().all(hex)).then(|| Self(text.to_owned()))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Puts a key together. Each part goes in with its length, so `ab` + `c`
/// and `a` + `bc` differ.
pub(crate) struct KeyMaker(Sha256);

impl KeyMaker {
    /// `kind`: what the object is, so a driver and a car of one name differ.
    pub fn new(kind: &str) -> Self {
        Self(Sha256::new()).text(kind)
    }

    pub fn text(mut self, text: &str) -> Self {
        self.0.update((text.len() as u64).to_le_bytes());
        self.0.update(text.as_bytes());
        self
    }

    pub fn number(self, number: impl Into<i64>) -> Self {
        self.text(&number.into().to_string())
    }

    /// A number that may be unknown.
    pub fn maybe(self, number: Option<impl Into<i64>>) -> Self {
        match number {
            Some(number) => self.number(number),
            None => self.text("-"),
        }
    }

    pub fn key(self, key: &Key) -> Self {
        self.text(&key.0)
    }

    /// To the second: not all formats keep more.
    pub fn time(self, at: Option<LocalDateTime>) -> Self {
        match at {
            Some(at) => self.text(&at.to_string()),
            None => self.text("-"),
        }
    }

    pub fn finish(self) -> Key {
        let hash = self.0.finalize();
        Key(hash[..16].iter().map(|b| format!("{b:02x}")).collect())
    }
}

/// Gives each of `items` its key and leaves out those there twice; returns
/// how many those were.
///
/// `identity` is what makes the object (a race: track and time). If several
/// objects share it, their `content` goes into the keys of all of them, so no
/// two objects ever share a key. Objects that share both are one.
pub(crate) fn settle<T>(
    items: &mut Vec<T>,
    identity: impl Fn(&T) -> Key,
    content: impl Fn(&T) -> Key,
    set: impl Fn(&mut T, Key),
) -> usize {
    let before = items.len();
    let mut contents: HashMap<Key, HashSet<Key>> = HashMap::new();
    items.retain(|item| {
        contents
            .entry(identity(item))
            .or_default()
            .insert(content(item))
    });
    for item in items.iter_mut() {
        let base = identity(item);
        let key = if contents.get(&base).is_some_and(|all| all.len() > 1) {
            KeyMaker::new("several")
                .key(&base)
                .key(&content(item))
                .finish()
        } else {
            base
        };
        set(item, key);
    }
    before - items.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_stay_as_they_are() {
        let key = KeyMaker::new("race")
            .text("Ring")
            .number(7)
            .maybe(None::<u32>);
        assert_eq!(key.finish().as_str(), "ec90e747f14e958f2063679410725d73");
    }

    #[test]
    fn parts_do_not_run_together() {
        let key = |a, b| KeyMaker::new("x").text(a).text(b).finish();
        assert_ne!(key("ab", "c"), key("a", "bc"));
    }

    #[test]
    fn objects_alike_get_keys_of_their_own_and_equal_ones_are_one() {
        let mut items = vec![
            ("a", 1, None),
            ("b", 1, None),
            ("b", 2, None),
            ("b", 1, None),
        ];
        let identity = |item: &(&str, i32, Option<Key>)| KeyMaker::new("t").text(item.0).finish();
        let dropped = settle(
            &mut items,
            identity,
            |item| KeyMaker::new("c").number(item.1).finish(),
            |item, key| item.2 = Some(key),
        );
        assert_eq!(dropped, 1);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].2, Some(identity(&items[0])));
        assert_ne!(items[1].2, items[2].2);
    }
}
