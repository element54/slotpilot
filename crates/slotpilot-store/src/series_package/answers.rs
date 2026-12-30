//! What whoever reads the package of a series is asked and told: who of it
//! is somebody here, what taking it over changes, and what it did.
//!
//! Everything of the package is named by the UUID it has there, everything
//! here by its id.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::results::ResultKind;
use crate::series::SeriesKind;
use crate::uuids::Uuid;

/// What a package holds, and who and what of it is not known here by a
/// UUID.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageContent))]
pub struct PackageContent {
    /// The SlotPilot version that wrote it.
    pub app_version: String,
    /// When it was written, in UTC by the clock there.
    pub created_at: String,
    pub series: PackageSeries,
    /// How many race days it has, and how many of them were driven.
    pub days: usize,
    pub driven_days: usize,
    pub results: usize,
    /// The drivers nobody here is known as yet; empty if everybody is.
    pub drivers: Vec<UnknownItem>,
    pub cars: Vec<UnknownItem>,
    pub teams: Vec<UnknownItem>,
}

/// The series of a package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageSeries))]
pub struct PackageSeries {
    pub uuid: Uuid,
    pub name: String,
    pub kind: SeriesKind,
    /// The same series here; `null` if it is new here.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub here: Option<NamedItem>,
}

/// Something here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageNamed))]
pub struct NamedItem {
    pub id: i64,
    pub name: String,
}

/// A driver, car or team of the package that is not known here by a UUID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageUnknown))]
pub struct UnknownItem {
    pub uuid: Uuid,
    pub name: String,
    pub traits: Traits,
    /// Who or what it is here, by id, unless a choice says otherwise;
    /// `null` is a new one, or nobody can tell (`open`).
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub suggested: Option<i64>,
    /// It may be several here, or several of the package may be the same
    /// here: a choice has to say which.
    pub open: bool,
    /// What here it may be: of the same name or already known by one of its
    /// UUIDs. A choice may name any other too.
    pub candidates: Vec<Candidate>,
}

/// A driver, car or team here that may be one of the package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageCandidate))]
pub struct Candidate {
    pub id: i64,
    pub name: String,
    pub traits: Traits,
    /// Another installation said it is the same.
    pub known: bool,
}

/// What tells one of the same name from another; left out where there is
/// nothing.
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageTraits))]
pub struct Traits {
    /// Of a driver or team.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub short_name: Option<String>,
    /// Of a driver, `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub birth_date: Option<String>,
    /// Of a car.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub maker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub model: Option<String>,
    /// The denominator of 1:n.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub scale: Option<u32>,
    /// The names of a team's drivers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// Of a driver or car: the photo in the package, below the upload's
    /// address (`photos/….jpg`); not for one here.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub photo: Option<String>,
}

/// Without the birth date, so that no log ever holds it.
impl std::fmt::Debug for Traits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Traits")
            .field("short_name", &self.short_name)
            .field("maker", &self.maker)
            .field("model", &self.model)
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}

/// What to do with a package. What it does not name goes as suggested, a
/// conflict as preselected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageChoices))]
#[serde(default, deny_unknown_fields)]
pub struct PackageChoices {
    /// Who the unknown drivers of the package are, by UUID: the id of the
    /// one here, or `null` for a new one.
    pub drivers: BTreeMap<Uuid, Option<i64>>,
    pub cars: BTreeMap<Uuid, Option<i64>>,
    pub teams: BTreeMap<Uuid, Option<i64>>,
    /// Which state of what was changed on both sides is taken, by UUID.
    pub conflicts: BTreeMap<Uuid, Side>,
    /// What is not taken over though it is new, by UUID. Without effect on
    /// what something taken over needs (`required`).
    pub leave_out: BTreeSet<Uuid>,
    /// What was deleted here and is taken over all the same, by UUID.
    pub take_deleted: BTreeSet<Uuid>,
}

/// One of two states of something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageSide))]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// As it is here.
    Here,
    /// As the package has it.
    There,
}

/// What taking the package over with some choices would change.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackagePreview))]
pub struct PackagePreview {
    /// Says what is here and what was chosen: sent with the import, which is
    /// refused once either is another.
    pub state: String,
    /// What would happen, by kind.
    pub counts: BTreeMap<PackageItemKind, PackageTally>,
    pub series: PreviewItem,
    /// In the order the series has them.
    pub days: Vec<PreviewItem>,
    pub results: Vec<PreviewItem>,
    pub drivers: Vec<PreviewItem>,
    pub cars: Vec<PreviewItem>,
    pub teams: Vec<PreviewItem>,
    pub race_profiles: Vec<PreviewItem>,
    pub notes: Vec<PackageNote>,
}

impl PackagePreview {
    /// Nothing yet, of the series `uuid`.
    pub(super) fn empty(uuid: Uuid) -> Self {
        Self {
            state: String::new(),
            counts: BTreeMap::new(),
            series: PreviewItem::unchanged(uuid),
            days: Vec::new(),
            results: Vec::new(),
            drivers: Vec::new(),
            cars: Vec::new(),
            teams: Vec::new(),
            race_profiles: Vec::new(),
            notes: Vec::new(),
        }
    }
}

/// What a package was taken over as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageDone))]
pub struct PackageDone {
    /// The series here.
    pub series: NamedItem,
    pub counts: BTreeMap<PackageItemKind, PackageTally>,
    pub notes: Vec<PackageNote>,
}

/// A kind of thing in a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageKind))]
#[serde(rename_all = "snake_case")]
pub enum PackageItemKind {
    Series,
    Days,
    Results,
    Drivers,
    Cars,
    Teams,
    RaceProfiles,
}

/// How many of a kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageTally))]
pub struct PackageTally {
    /// Made here.
    pub new: usize,
    /// Changed here.
    pub updated: usize,
    /// The same on both sides.
    pub unchanged: usize,
    /// Stays as it is here though the package has it otherwise.
    pub kept: usize,
    /// Not taken over, so it is not here afterwards.
    pub left_out: usize,
}

/// What the package means for one thing.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageItem))]
pub struct PreviewItem {
    pub uuid: Uuid,
    /// The one here; `null` if there is none.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub id: Option<i64>,
    /// Of a race day it may be empty: then its place in the series says its
    /// number. Of a result that of its race profile, unless race control
    /// named the run.
    pub name: String,
    pub status: ItemStatus,
    /// Whether the state of the package is taken over.
    pub taken: bool,
    /// Something else taken over needs it, so leaving it out has no effect.
    pub required: bool,
    /// Why the state here stays, of `kept`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub reason: Option<KeptReason>,
    /// When it was deleted here, in UTC, of `deleted`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub deleted_at: Option<String>,
    /// Of `conflict`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub conflict: Option<Conflict>,
    /// What differs, of `updated`, `conflict` and `kept`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub differences: Vec<Difference>,
    /// Of a race day the day driven or planned, of a result the day,
    /// `YYYY-MM-DD` in the time of the service.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub date: Option<String>,
    /// The name of the track of a race day or a result.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub track: Option<String>,
    /// Of a race day: whether it was driven where the package was written.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub driven: Option<bool>,
    /// Of a result.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub result_kind: Option<ResultKind>,
    /// Of a heat its number.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub heat: Option<usize>,
    /// Of a result the race day it is of, by UUID; with the day it is taken
    /// over or left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub day: Option<Uuid>,
}

impl PreviewItem {
    pub(super) fn unchanged(uuid: Uuid) -> Self {
        Self {
            uuid,
            id: None,
            name: String::new(),
            status: ItemStatus::Unchanged,
            taken: false,
            required: false,
            reason: None,
            deleted_at: None,
            conflict: None,
            differences: Vec::new(),
            date: None,
            track: None,
            driven: None,
            result_kind: None,
            heat: None,
            day: None,
        }
    }
}

/// How the state of the package compares with what is here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageItemStatus))]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    /// Not here yet.
    New,
    /// Changed there only: the state here is replaced.
    Updated,
    /// Changed on both sides: a choice says which state is taken.
    Conflict,
    /// The state here stays; `reason` says why.
    Kept,
    /// The same on both sides.
    Unchanged,
    /// It was here and was deleted: not taken unless chosen.
    Deleted,
}

/// Why something here stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageKeptReason))]
#[serde(rename_all = "snake_case")]
pub enum KeptReason {
    /// It was changed here only.
    NewerHere,
    /// The race day was driven here and is only planned there.
    DrivenHere,
    /// The result that counts for the race day was deleted there, but was
    /// driven here or at a third track: it goes on counting here.
    DeletedThere,
    /// The race day is of another series here, or was taken out of this one.
    NotInSeries,
    /// A race profile of another content: only what is planned drives by it,
    /// and results have their rules in them.
    OwnProfile,
}

/// Something changed on both sides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageConflict))]
pub struct Conflict {
    /// When it was changed last, in UTC by the clock of each side; `null` if
    /// not known.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub here_changed_at: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub there_changed_at: Option<String>,
    /// The side changed later, or here if nobody knows.
    pub preselected: Side,
    /// The side taken with these choices.
    pub side: Side,
}

/// A value that is another one here than in the package.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageDifference))]
pub struct Difference {
    pub field: PackageField,
    /// The value as the API has it elsewhere: a name, a number, `true`,
    /// `2027-03-14`; `null` for none and for a list. A photo or melody is
    /// its file in the package (`photos/….jpg`), of one here its name only.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub here: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub there: Option<String>,
    /// Of a list what only the one here has: entrants, sections of a plan
    /// (`race: Sprint`), drivers of a team, penalties, corrections. Both are
    /// empty if only the order differs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub only_here: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub only_there: Vec<String>,
}

/// The field alone: a value may be a birth date, which no log holds.
impl std::fmt::Debug for Difference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Difference").field(&self.field).finish()
    }
}

/// A field of something in a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageField))]
#[serde(rename_all = "snake_case")]
pub enum PackageField {
    // Of several kinds.
    Name,
    ShortName,
    SpokenName,
    Photo,
    Melody,
    Entrants,
    Plan,
    // Of the series.
    Kind,
    Points,
    /// As many points for the first as entries started.
    Linear,
    FastestLap,
    Pole,
    Participation,
    DropResults,
    TieBreak,
    Closed,
    // Of a race day.
    Date,
    Track,
    Cancelled,
    /// When it began, in UTC.
    Driven,
    /// The result that counts as its race.
    Race,
    /// The result that says who had the pole.
    Qualifying,
    // Of a driver.
    FirstName,
    LastName,
    BirthDate,
    Guest,
    PreferredCar,
    // Of a car.
    Maker,
    Model,
    Scale,
    Class,
    // Of a team.
    Members,
    // Of a result.
    /// Whom it names, once somebody of the package is said to be another one
    /// here than before.
    Drivers,
    Cars,
    Teams,
    Certificate,
    Penalties,
    Corrections,
    Standings,
    /// Something of the result not named otherwise.
    Document,
}

/// Something to tell whoever takes the package over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageNote))]
pub struct PackageNote {
    pub what: PackageNoteKind,
    /// What it is about, by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub name: Option<String>,
    pub count: usize,
}

/// What a note says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesPackageNoteKind))]
#[serde(rename_all = "snake_case")]
pub enum PackageNoteKind {
    /// Results brought in one by one before 0.4.0 that look like ones of the
    /// package but are not the same: both are here then.
    SimilarResults,
    /// Results brought in one by one before 0.4.0 that are ones of the
    /// package: those take their place.
    ResultsReplaced,
    /// Results deleted there that go on counting for their race days here,
    /// as they were driven here or at a third track.
    StillCount,
}
