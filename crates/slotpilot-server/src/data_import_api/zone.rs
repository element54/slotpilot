//! The name of the computer's time zone, to say by which clock the times
//! of an import are read. They are turned by the C library, which needs no
//! name; this is only for people.

use std::path::Path;

use slotpilot_store::{Database, DbError};

/// E.g. `Europe/Berlin`, or the difference to UTC now, e.g. `UTC+01:00`,
/// where the system does not tell the name.
pub fn zone_name(db: &Database) -> Result<String, DbError> {
    let named = std::env::var("TZ")
        .ok()
        .and_then(|zone| known(zone.trim_start_matches(':')))
        .or_else(|| {
            // A link to the zone's rules on Linux and macOS.
            let rules = std::fs::canonicalize("/etc/localtime").ok()?;
            of_rules(&rules)
        });
    match named {
        Some(name) => Ok(name),
        None => db.utc_offset(),
    }
}

/// The zone whose rules are in the file `rules`.
fn of_rules(rules: &Path) -> Option<String> {
    let path = rules.to_str()?;
    known(path.split_once("/zoneinfo/")?.1)
}

/// `name`, if it looks like one of a zone and not like rules.
fn known(name: &str) -> Option<String> {
    let name = name
        .strip_prefix("posix/")
        .or_else(|| name.strip_prefix("right/"))
        .unwrap_or(name);
    let fits = |c: char| c.is_ascii_alphanumeric() || "/_+-".contains(c);
    (name == "UTC" || name.contains('/') && !name.starts_with('/') && name.chars().all(fits))
        .then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_is_named_by_the_file_with_its_rules() {
        let of = |path: &str| of_rules(Path::new(path));
        let berlin = Some("Europe/Berlin".to_owned());
        assert_eq!(of("/usr/share/zoneinfo/Europe/Berlin"), berlin);
        assert_eq!(of("/var/db/timezone/zoneinfo/Europe/Berlin"), berlin);
        assert_eq!(of("/etc/localtime"), None);
    }

    #[test]
    fn rules_in_place_of_a_name_are_no_name() {
        assert_eq!(known("CET-1CEST,M3.5.0,M10.5.0/3"), None);
        assert_eq!(known("/etc/own"), None);
        assert_eq!(known("UTC").as_deref(), Some("UTC"));
    }
}
