//! Certificates of saved results: the texts printed on them, kept with
//! each result so that a reprint looks the same, and the design printed
//! last, offered first next time (a setting, see `settings.rs`).
//!
//! The texts live in a column of their own next to the result's document,
//! not in the document: the service replaces the document of a run while it
//! goes on (e.g. the overall result of a race in heats after each heat),
//! and the texts must survive that. They are not part of the exported
//! `slotpilot.result` file either; they belong to the printout.

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::{Database, DbError};
use crate::extensions::is_part_id;
use crate::results::ResultId;

/// The longest text a certificate takes, in characters.
pub const MAX_CERTIFICATE_TEXT_CHARS: usize = 200;

/// The texts on the certificates of a result, as race control set them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct CertificateTexts {
    /// The event, e.g. "Club race December".
    pub event: String,
    /// Where it was driven, e.g. the track's name.
    pub location: String,
    /// The day as printed, e.g. "11 December 2026".
    pub date: String,
    /// Under the signature line, e.g. "Race control".
    pub signature: String,
}

impl CertificateTexts {
    /// The texts with outer spaces removed.
    pub fn trimmed(&self) -> Self {
        CertificateTexts {
            event: self.event.trim().to_owned(),
            location: self.location.trim().to_owned(),
            date: self.date.trim().to_owned(),
            signature: self.signature.trim().to_owned(),
        }
    }

    /// Whether every text is at most [`MAX_CERTIFICATE_TEXT_CHARS`] long.
    pub fn fits(&self) -> bool {
        [&self.event, &self.location, &self.date, &self.signature]
            .iter()
            .all(|text| text.chars().count() <= MAX_CERTIFICATE_TEXT_CHARS)
    }
}

/// The look of a certificate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CertificateDesign {
    /// Formal: a gold double frame and a laurel wreath.
    #[default]
    Classic,
    /// Modern motorsport: a checkered band, stripes and a driver photo.
    Motorsport,
    /// Minimal, Swiss style: black and white with one red accent.
    Minimal,
    /// A race poster of the 60s and 70s.
    Retro,
    /// Colourful, for children.
    Kids,
}

impl CertificateDesign {
    /// Every design, in the order the print view offers them.
    pub const ALL: [CertificateDesign; 5] = [
        CertificateDesign::Classic,
        CertificateDesign::Motorsport,
        CertificateDesign::Minimal,
        CertificateDesign::Retro,
        CertificateDesign::Kids,
    ];

    /// Their names, as kept in the settings: no certificate design package
    /// may take one as its id, so that a name in the setting always means
    /// the design built in.
    pub const NAMES: [&'static str; 5] = ["classic", "motorsport", "minimal", "retro", "kids"];

    /// As kept in the settings.
    pub fn as_str(self) -> &'static str {
        match self {
            CertificateDesign::Classic => "classic",
            CertificateDesign::Motorsport => "motorsport",
            CertificateDesign::Minimal => "minimal",
            CertificateDesign::Retro => "retro",
            CertificateDesign::Kids => "kids",
        }
    }

    /// The design kept as `value`; `None` for one this version does not
    /// know.
    pub(crate) fn from_str(value: &str) -> Option<Self> {
        CertificateDesign::ALL
            .into_iter()
            .find(|design| design.as_str() == value)
    }
}

/// The design certificates are printed in, as the `certificate_design`
/// setting keeps it: one of those built into the UI, or a certificate
/// design of a package, named by its id `<package>/<part>`. A part's id
/// has a `/`, a design built in none, so the text kept is never
/// ambiguous.
///
/// Reading it is the migration: a name kept by an older version is the
/// design built in it names; nothing on disk is rewritten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CertificateChoice {
    /// A design built into the UI.
    Builtin(CertificateDesign),
    /// The id of a certificate design of a package, `<package>/<part>`.
    /// Whether it still exists, or has a problem, is for the caller to
    /// find out.
    Own(String),
}

impl Default for CertificateChoice {
    /// The classic design, chosen until another one is.
    fn default() -> Self {
        CertificateChoice::Builtin(CertificateDesign::Classic)
    }
}

impl From<CertificateDesign> for CertificateChoice {
    fn from(design: CertificateDesign) -> Self {
        CertificateChoice::Builtin(design)
    }
}

impl CertificateChoice {
    /// The choice `value` names: a design built in for one of
    /// [`CertificateDesign::NAMES`], one of a package for anything else of
    /// the form of a part's id ([`is_part_id`]); `None` for anything else,
    /// such as the bare package id an older version kept.
    pub fn parse(value: &str) -> Option<Self> {
        if let Some(design) = CertificateDesign::from_str(value) {
            Some(CertificateChoice::Builtin(design))
        } else if is_part_id(value) {
            Some(CertificateChoice::Own(value.to_owned()))
        } else {
            None
        }
    }

    /// The choice kept as `value` in the settings, as [`parse`](Self::parse)
    /// reads it; the classic design for a value that names none.
    pub fn from_setting(value: &str) -> Self {
        CertificateChoice::parse(value).unwrap_or_default()
    }

    /// As kept in the settings: the design's name or the part's id.
    pub fn as_setting(&self) -> &str {
        match self {
            CertificateChoice::Builtin(design) => design.as_str(),
            CertificateChoice::Own(id) => id,
        }
    }
}

/// The texts kept as `json`; `None` for none or ones that cannot be read.
pub(crate) fn parse_texts(json: Option<String>) -> Option<CertificateTexts> {
    json.and_then(|json| serde_json::from_str(&json).ok())
}

impl Database {
    /// The certificate texts of result `id`; `None` if none were set or
    /// there is no such result.
    #[cfg(test)]
    pub fn result_certificate(&self, id: ResultId) -> Result<Option<CertificateTexts>, DbError> {
        use rusqlite::OptionalExtension;

        let json: Option<Option<String>> = self
            .conn()
            .query_row(
                "SELECT certificate FROM results WHERE id = ?1",
                [id.0],
                |row| row.get(0),
            )
            .optional()?;
        Ok(parse_texts(json.flatten()))
    }

    /// Sets the certificate texts of result `id`, or with `None` forgets
    /// them; `false` if there is no such result. The result's document
    /// stays as it is.
    pub fn set_result_certificate(
        &self,
        id: ResultId,
        texts: Option<&CertificateTexts>,
    ) -> Result<bool, DbError> {
        let json = texts.map(|texts| serde_json::to_string(texts).expect("texts serialize"));
        Ok(self.conn().execute(
            "UPDATE results SET certificate = ?2 WHERE id = ?1",
            params![id.0, json],
        )? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::tests::sample;

    fn texts(event: &str) -> CertificateTexts {
        CertificateTexts {
            event: event.to_owned(),
            location: "Home track".to_owned(),
            date: "11 December 2026".to_owned(),
            signature: "Race control".to_owned(),
        }
    }

    #[test]
    fn the_names_are_those_kept_in_the_settings() {
        let names: Vec<&str> = CertificateDesign::ALL.iter().map(|d| d.as_str()).collect();
        assert_eq!(names, CertificateDesign::NAMES);
        for design in CertificateDesign::ALL {
            assert_eq!(CertificateDesign::from_str(design.as_str()), Some(design));
        }
    }

    /// The UI draws the built-in designs; its list (`designs` in
    /// `ui/src/lib/certificates.ts`) is the same as the one reserved here.
    #[test]
    fn the_names_are_the_designs_the_ui_draws() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/lib/certificates.ts");
        let source = std::fs::read_to_string(path).unwrap();
        let start = source
            .find("export const designs")
            .expect("the list of designs");
        let list = &source[start..];
        let list = &list[list.find("= [").expect("its start") + 3..];
        let list = &list[..list.find(']').expect("its end")];
        let names: Vec<&str> = list
            .split(',')
            .map(|name| name.trim().trim_matches('\''))
            .filter(|name| !name.is_empty())
            .collect();
        assert_eq!(names, CertificateDesign::NAMES);
    }

    #[test]
    fn a_result_has_no_certificate_texts_until_set() {
        let db = Database::open_in_memory().unwrap();
        let id = db.save_result("run", &sample()).unwrap();
        assert_eq!(db.result_certificate(id).unwrap(), None);
        assert_eq!(db.result(id).unwrap().unwrap().certificate, None);
    }

    #[test]
    fn certificate_texts_are_kept_with_the_result_and_can_be_forgotten() {
        let db = Database::open_in_memory().unwrap();
        let id = db.save_result("run", &sample()).unwrap();
        assert!(
            db.set_result_certificate(id, Some(&texts("Club race")))
                .unwrap()
        );
        assert_eq!(db.result_certificate(id).unwrap(), Some(texts("Club race")));
        assert_eq!(
            db.result(id).unwrap().unwrap().certificate,
            Some(texts("Club race"))
        );
        assert_eq!(
            db.results().unwrap()[0].certificate,
            Some(texts("Club race"))
        );
        assert!(db.set_result_certificate(id, None).unwrap());
        assert_eq!(db.result_certificate(id).unwrap(), None);
    }

    #[test]
    fn certificate_texts_survive_a_new_document_of_the_result() {
        let db = Database::open_in_memory().unwrap();
        let id = db.save_or_replace_result("run", &sample()).unwrap();
        db.set_result_certificate(id, Some(&texts("Club race")))
            .unwrap();
        let mut changed = sample();
        changed.ended_at = "2026-12-06T15:00:00Z".to_owned();
        assert_eq!(db.save_or_replace_result("run", &changed).unwrap(), id);
        let saved = db.result(id).unwrap().unwrap();
        assert_eq!(saved.result.ended_at, "2026-12-06T15:00:00Z");
        assert_eq!(saved.certificate, Some(texts("Club race")));
    }

    #[test]
    fn certificate_texts_of_an_unknown_result_are_not_set() {
        let db = Database::open_in_memory().unwrap();
        assert!(
            !db.set_result_certificate(ResultId(7), Some(&texts("x")))
                .unwrap()
        );
        assert_eq!(db.result_certificate(ResultId(7)).unwrap(), None);
    }

    #[test]
    fn unreadable_certificate_texts_count_as_none() {
        let db = Database::open_in_memory().unwrap();
        let id = db.save_result("run", &sample()).unwrap();
        db.conn()
            .execute(
                "UPDATE results SET certificate = 'not json' WHERE id = ?1",
                [id.0],
            )
            .unwrap();
        assert_eq!(db.result_certificate(id).unwrap(), None);
        assert_eq!(db.result(id).unwrap().unwrap().certificate, None);
    }

    #[test]
    fn texts_are_trimmed_and_limited_in_length() {
        let padded = CertificateTexts {
            event: "  Club race ".to_owned(),
            location: "\tHome\n".to_owned(),
            date: " today".to_owned(),
            signature: "Race control  ".to_owned(),
        };
        assert_eq!(
            padded.trimmed(),
            CertificateTexts {
                event: "Club race".to_owned(),
                location: "Home".to_owned(),
                date: "today".to_owned(),
                signature: "Race control".to_owned(),
            }
        );
        let mut long = texts(&"ä".repeat(MAX_CERTIFICATE_TEXT_CHARS));
        assert!(long.fits());
        long.signature = "x".repeat(MAX_CERTIFICATE_TEXT_CHARS + 1);
        assert!(!long.fits());
    }

    #[test]
    fn the_names_kept_by_older_versions_are_the_designs_built_in() {
        for (name, design) in CertificateDesign::NAMES
            .into_iter()
            .zip(CertificateDesign::ALL)
        {
            let choice = CertificateChoice::from_setting(name);
            assert_eq!(choice, CertificateChoice::Builtin(design));
            assert_eq!(CertificateChoice::parse(name), Some(choice));
        }
    }

    #[test]
    fn a_parts_id_names_a_design_of_a_package() {
        let forty = "x".repeat(40);
        for id in ["club/frame", "2026/a", "a/b", &format!("{forty}/{forty}")] {
            let own = CertificateChoice::Own(id.to_owned());
            assert_eq!(CertificateChoice::from_setting(id), own);
            assert_eq!(CertificateChoice::parse(id), Some(own));
        }
    }

    #[test]
    fn anything_else_is_the_classic_design() {
        for value in [
            "",
            " ",
            "Classic",
            "classic ",
            "Club frame",
            "club_frame",
            "-frame",
            "ünicode",
            &"x".repeat(41),
            // A package's id alone, as older versions kept it.
            "club-frame",
            "club/",
            "club/frame/x",
        ] {
            assert_eq!(CertificateChoice::parse(value), None, "{value:?}");
            assert_eq!(
                CertificateChoice::from_setting(value),
                CertificateChoice::Builtin(CertificateDesign::Classic),
                "{value:?}"
            );
        }
        assert_eq!(
            CertificateChoice::default(),
            CertificateChoice::Builtin(CertificateDesign::Classic)
        );
    }

    #[test]
    fn a_choice_is_kept_as_it_reads() {
        let mut choices: Vec<CertificateChoice> = CertificateDesign::ALL
            .into_iter()
            .map(CertificateChoice::from)
            .collect();
        choices.push(CertificateChoice::Own("club-frame/frame".to_owned()));
        for choice in choices {
            assert_eq!(CertificateChoice::from_setting(choice.as_setting()), choice);
        }
        assert_eq!(
            CertificateChoice::Own("club-frame/frame".to_owned()).as_setting(),
            "club-frame/frame"
        );
        assert_eq!(
            CertificateChoice::Builtin(CertificateDesign::Kids).as_setting(),
            "kids"
        );
    }

    #[test]
    fn designs_are_kept_by_name() {
        for design in [
            CertificateDesign::Classic,
            CertificateDesign::Motorsport,
            CertificateDesign::Minimal,
            CertificateDesign::Retro,
            CertificateDesign::Kids,
        ] {
            assert_eq!(CertificateDesign::from_str(design.as_str()), Some(design));
        }
        assert_eq!(CertificateDesign::from_str("baroque"), None);
    }
}
