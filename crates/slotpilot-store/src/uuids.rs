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
