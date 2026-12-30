//! UUIDs: made at random, and read in the one form files may have.

pub use uuid::Uuid;

/// A new random UUID (version 4).
pub fn new_uuid() -> Uuid {
    Uuid::new_v4()
}

/// `text` as a UUID in its usual form, 36 characters with hyphens, in lower
/// or upper case; `None` for anything else.
pub fn parse_uuid(text: &str) -> Option<Uuid> {
    // The other forms the crate reads have other lengths.
    (text.len() == 36)
        .then(|| Uuid::try_parse(text).ok())
        .flatten()
}

/// UUIDs in files, for `serde(with)`: written in their usual form and read
/// in no other. For a UUID, one that may be `null`, and lists of both.
pub(crate) mod as_text {
    use serde::de::DeserializeOwned;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{Uuid, parse_uuid};

    /// A UUID as a file has it.
    #[derive(Clone, Copy)]
    pub(crate) struct Text(Uuid);

    impl Serialize for Text {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_str(&self.0)
        }
    }

    impl<'de> Deserialize<'de> for Text {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let text = String::deserialize(deserializer)?;
            let uuid = parse_uuid(&text);
            uuid.map(Text)
                .ok_or_else(|| serde::de::Error::custom("not a UUID"))
        }
    }

    /// What holds UUIDs, and the same with their texts.
    pub(crate) trait Uuids: Sized {
        type Texts: Serialize + DeserializeOwned;
        fn to_texts(&self) -> Self::Texts;
        fn from_texts(texts: Self::Texts) -> Self;
    }

    impl Uuids for Uuid {
        type Texts = Text;
        fn to_texts(&self) -> Text {
            Text(*self)
        }
        fn from_texts(text: Text) -> Self {
            text.0
        }
    }

    impl<T: Uuids> Uuids for Option<T> {
        type Texts = Option<T::Texts>;
        fn to_texts(&self) -> Self::Texts {
            self.as_ref().map(T::to_texts)
        }
        fn from_texts(texts: Self::Texts) -> Self {
            texts.map(T::from_texts)
        }
    }

    impl<T: Uuids> Uuids for Vec<T> {
        type Texts = Vec<T::Texts>;
        fn to_texts(&self) -> Self::Texts {
            self.iter().map(T::to_texts).collect()
        }
        fn from_texts(texts: Self::Texts) -> Self {
            texts.into_iter().map(T::from_texts).collect()
        }
    }

    pub(crate) fn serialize<T: Uuids, S: Serializer>(
        uuids: &T,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        uuids.to_texts().serialize(serializer)
    }

    pub(crate) fn deserialize<'de, T: Uuids, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<T, D::Error> {
        T::Texts::deserialize(deserializer).map(T::from_texts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_are_read_as_they_are_written_and_in_no_other_form() {
        let uuid = new_uuid();
        assert_ne!(uuid, new_uuid());
        assert_eq!(uuid.get_version_num(), 4);
        assert_eq!(parse_uuid(&uuid.to_string()), Some(uuid));
        assert_eq!(parse_uuid(&uuid.to_string().to_uppercase()), Some(uuid));
        for other in [
            uuid.simple().to_string(),
            uuid.braced().to_string(),
            uuid.urn().to_string(),
            format!(" {uuid}"),
            "x".repeat(36),
            String::new(),
        ] {
            assert_eq!(parse_uuid(&other), None, "{other:?}");
        }
    }
}
