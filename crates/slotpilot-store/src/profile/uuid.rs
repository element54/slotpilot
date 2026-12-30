//! The UUID of a profile in its file: read, and written into a file whose
//! other content stays as it is.

use std::ops::Range;

use serde_json::Value;

use super::{ProfileError, invalid, write};
use crate::uuids::{Uuid, parse_uuid};

/// The `uuid` of a file, checked.
pub(super) fn file_uuid(text: Option<&str>) -> Result<Option<Uuid>, ProfileError> {
    text.map(|text| parse_uuid(text).ok_or_else(|| invalid("uuid is not a UUID")))
        .transpose()
}

/// The valid UUID in the profile file `json`, whatever else is wrong with
/// it.
pub(crate) fn uuid_in(json: &str) -> Option<Uuid> {
    let file: Value = serde_json::from_str(json).ok()?;
    parse_uuid(file.get("uuid")?.as_str()?)
}

/// The profile file `json` without its `uuid`, if it has one that is not
/// valid; else `None`.
pub(crate) fn without_invalid_uuid(json: &str) -> Option<String> {
    let mut file: Value = serde_json::from_str(json).ok()?;
    let found = file.get("uuid")?;
    if found.as_str().and_then(parse_uuid).is_some() {
        return None;
    }
    file.as_object_mut()?.remove("uuid");
    Some(file.to_string())
}

/// The profile file `json` with `uuid` as its UUID: in place of the one it
/// has, else after its `version`. Everything else stays as it is written,
/// also what a newer version would write in another form.
pub(crate) fn with_uuid(json: &str, uuid: Uuid) -> String {
    let Ok(mut wanted) = serde_json::from_str::<Value>(json) else {
        return json.to_owned();
    };
    let Some(file) = wanted.as_object_mut() else {
        return json.to_owned();
    };
    file.insert("uuid".to_owned(), uuid.to_string().into());
    let edited = if let Some((_, value)) = entry(json, "\"uuid\"") {
        let (before, after) = (&json[..value.start], &json[value.end..]);
        Some(format!("{before}\"{uuid}\"{after}"))
    } else {
        entry(json, "\"version\"").map(|(key, value)| {
            // On a line of its own, indented alike, where `version` is.
            let space = &json[json[..key].trim_end().len()..key];
            let (before, after) = (&json[..value.end], &json[value.end..]);
            format!("{before},{space}\"uuid\": \"{uuid}\"{after}")
        })
    };
    // The text was only searched, not parsed: held to what it must say, for
    // a file with e.g. the name "version" before its version.
    edited
        .filter(|edited| serde_json::from_str::<Value>(edited).is_ok_and(|file| file == wanted))
        .unwrap_or_else(|| write(&wanted))
}

/// Where the first `key` (with its quotes) is in `json`, and its value.
fn entry(json: &str, key: &str) -> Option<(usize, Range<usize>)> {
    let at = json.find(key)?;
    let rest = json[at + key.len()..].trim_start().strip_prefix(':')?;
    let rest = rest.trim_start();
    let start = json.len() - rest.len();
    let mut values = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
    values.next()?.ok()?;
    Some((at, start..start + values.byte_offset()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0b4ff8a2-6a0d-4f0e-9f5e-0a4c3f1d2e3b";

    fn uuid() -> Uuid {
        parse_uuid(UUID).unwrap()
    }

    #[test]
    fn a_uuid_is_added_after_the_version_and_nothing_else_changes() {
        for (file, expected) in [
            (
                "{\n  \"format\": \"x\",\n  \"version\": 2,\n  \"name\": \"A\"\n}\n",
                format!(
                    "{{\n  \"format\": \"x\",\n  \"version\": 2,\n  \"uuid\": \"{UUID}\",\n  \"name\": \"A\"\n}}\n"
                ),
            ),
            (
                "{\r\n\t\"b\" : 1.50,\r\n\t\"version\" : 2\r\n}",
                format!(
                    "{{\r\n\t\"b\" : 1.50,\r\n\t\"version\" : 2,\r\n\t\"uuid\": \"{UUID}\"\r\n}}"
                ),
            ),
            (
                r#"{"version":1,"format":"x"}"#,
                format!(r#"{{"version":1,"uuid": "{UUID}","format":"x"}}"#),
            ),
        ] {
            assert_eq!(with_uuid(file, uuid()), expected);
        }
    }

    #[test]
    fn a_uuid_replaces_the_one_a_file_has() {
        for old in ["\"\"", "null", "17", "[1, {\"a\": \"}\"}]", "\"a \\\" b\""] {
            let file = format!("{{\"version\": 2, \"uuid\" : {old} , \"z\": 1, \"a\": 2}}");
            assert_eq!(
                with_uuid(&file, uuid()),
                format!("{{\"version\": 2, \"uuid\" : \"{UUID}\" , \"z\": 1, \"a\": 2}}")
            );
        }
    }

    #[test]
    fn a_file_whose_text_misleads_is_written_anew_with_the_same_content() {
        for file in [
            r#"{"name": "version", "version": 2}"#,
            r#"{"name": "uuid", "version": 2}"#,
            r#"{"lane": {"version": 1}, "version": 2}"#,
            r#"{"lane": {"uuid": "x"}, "version": 2}"#,
        ] {
            let mut expected: Value = serde_json::from_str(file).unwrap();
            expected["uuid"] = UUID.into();
            let written = with_uuid(file, uuid());
            assert_eq!(serde_json::from_str::<Value>(&written).unwrap(), expected);
        }
    }

    #[test]
    fn only_an_invalid_uuid_is_taken_out() {
        assert_eq!(without_invalid_uuid(r#"{"a": 1}"#), None);
        assert_eq!(
            without_invalid_uuid(&format!(r#"{{"a": 1, "uuid": "{UUID}"}}"#)),
            None
        );
        for invalid in ["\"x\"", "null", "3"] {
            let file = format!(r#"{{"a": 1, "uuid": {invalid}}}"#);
            assert_eq!(without_invalid_uuid(&file).unwrap(), r#"{"a":1}"#);
            assert_eq!(uuid_in(&file), None);
        }
        assert_eq!(uuid_in(&format!(r#"{{"uuid": "{UUID}"}}"#)), Some(uuid()));
        assert_eq!(uuid_in("{"), None);
    }
}
