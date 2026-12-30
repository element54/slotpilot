//! Storage in the data folder:
//!
//! - track and race profiles as JSON files in `tracks/` and `races/`
//!   ([`ProfileDir`]), described by the JSON Schemas in `schemas/` at the
//!   top of the repository;
//! - the SQLite database `slotpilot.db` ([`Database`]) with users and their
//!   sessions, settings, drivers, teams, cars and which of them are on which
//!   lane;
//! - API tokens for programs, stored by the hash of their secret
//!   ([`ApiToken`]);
//! - presets of race views in the database ([`Preset`]);
//! - driver and car photos as files in `photos/` ([`Photos`]), the slide
//!   show's own images there too ([`SlideImages`]), and the logos of track
//!   profiles beside them in `tracks/` ([`TrackLogos`]);
//! - winner melodies of drivers and teams as files in `melodies/`
//!   ([`Melodies`]);
//! - drivers and cars exported to and imported from a file each
//!   ([`DriversFile`], [`CarsFile`]);
//! - results of finished runs in the database, exported as JSON and CSV
//!   ([`RaceResult`]), the names race control gives runs ([`run_names`]),
//!   with the records and the statistics of drivers, cars
//!   and teams worked out from them ([`statistics`]), and how much went on
//!   at the track ([`activity`]);
//! - the lap log: every lap driven with who drove it, and the passes that
//!   did not count ([`lap_log`]);
//! - taking over the data of another race program, completing it and taking
//!   it back ([`data_import`]);
//! - race series with their rounds and points schemes, their tables worked
//!   out from the results assigned ([`series`]);
//! - the UUIDs that tell drivers, cars, teams, series, race days and
//!   results apart across installations, when each was changed and what was
//!   deleted ([`identity`]);
//! - what is known of the tracks of other installations
//!   ([`foreign_tracks`]);
//! - the package that takes a series to another installation
//!   ([`series_package`]);
//! - race evenings: templates of their sections and the evenings with
//!   where each stands ([`evening`]), their overview worked out from the
//!   results of their runs ([`evening_overview`]), and planning them,
//!   alone or as the rounds of a series ([`evening_plan`]);
//! - guests signing themselves up by QR code, waiting for race control
//!   ([`signups`]);
//! - the slide show of idle race views: its settings, the latest races and
//!   highlights of the statistics it shows ([`slideshow`]), and the fun
//!   facts and quiz questions for it ([`fun_facts`], [`race_moments`]);
//! - who speaks the announcements, as a table of entries in the order they
//!   are preferred ([`speech_entries`]);
//! - the log of race control's commands, apart from the results
//!   ([`LoggedCommand`]);
//! - the journal of the run under way, to rebuild it after a crash
//!   ([`Database::write_journal`]);
//! - extension packages in `extensions/`, such as themes, imported from
//!   and exported to ZIP archives ([`extensions`], [`theme`]), beside the
//!   themes built into the program ([`builtin_themes`]), and the formats of
//!   layouts of race views ([`layout_file`]) and certificate designs
//!   ([`certificate_file`]); whether each package is on, in the database
//!   ([`extension_state`]);
//! - a backup of all of it in one ZIP file, and restoring one ([`backup`]),
//!   also made by the service itself on a schedule ([`auto_backup`]) and
//!   before it brings the database up to date for a new version
//!   ([`update_backup`]).

pub mod activity;
pub mod api_tokens;
pub mod atomic_file;
pub mod auto_backup;
pub mod backup;
pub mod birth_date;
pub mod builtin_themes;
pub mod calendar;
pub mod cars;
pub mod certificate_file;
pub mod certificates;
pub mod command_log;
pub mod consistency;
pub mod csv;
pub mod data_import;
pub mod db;
pub mod device_pins;
pub mod drivers;
pub mod entrants;
pub mod evening;
pub mod evening_overview;
pub mod evening_plan;
pub mod extension_state;
pub mod extensions;
pub mod foreign_tracks;
pub mod form;
pub mod fun_facts;
pub mod identity;
pub mod journal;
pub mod lanes;
pub mod lap_log;
pub mod layout_file;
pub mod melodies;
pub mod namesakes;
pub mod overall;
pub mod photo_image;
pub mod photos;
pub mod placeholders;
pub mod plugin_file;
pub mod presets;
pub mod profile;
pub mod profile_dir;
pub mod race_moments;
pub mod record;
pub mod records;
pub mod result_bounds;
pub mod result_bracket;
pub mod result_corrections;
pub mod result_import;
pub mod result_penalties;
pub mod result_track;
pub mod results;
pub mod roster_file;
pub mod run_names;
pub mod scale;
pub mod series;
pub mod series_file;
pub mod series_package;
pub mod series_table;
pub mod settings;
pub mod signups;
pub mod slideshow;
pub mod speech_entries;
pub mod statistics;
pub mod svg;
pub mod teams;
pub mod temporary_files;
pub mod theme;
pub mod update_backup;
pub mod users;
pub mod uuids;
mod zip_paths;

pub use activity::{Activity, ActivityQuery, ActivitySource, LaneLengths};
pub use api_tokens::{ApiToken, NewApiToken};
pub use atomic_file::{AtomicFile, CommitError, write_atomic, write_atomic_new};
pub use auto_backup::{
    AUTO_BACKUP_PREFIX, AutoBackupError, AutoBackupJob, AutoBackupSettings, AutoBackupState,
    BackupDone, BackupFailure, BackupFailureKind, BackupFile, BackupFileKind, BackupNotice,
    BackupSchedule, IMPORT_BACKUP_PREFIX, MAX_KEEP, SAFETY_BACKUP_PREFIX, SettingsProblem,
    UPDATE_BACKUP_PREFIX, Weekday, backup_files, local_time, order_backup_files,
    prune_auto_backups, unix_seconds,
};
pub use backup::{
    BACKUP_FORMAT, BACKUP_VERSION, BACKUPS_FOLDER, BackupError, Content, DatabaseCopy, Limits,
    Manifest, Recovered, StagedRestore, recover_restore, stage_restore, write_backup,
    write_backup_of,
};
pub use birth_date::{BirthDate, MIN_BIRTH_YEAR};
pub use calendar::{Day, LocalTime, Period};
pub use cars::{Car, CarId, CarInput};
pub use certificates::{CertificateDesign, CertificateTexts, MAX_CERTIFICATE_TEXT_CHARS};
pub use command_log::{
    CommandAction, CommandButton, CommandGiver, CommandLogEntry, CommandLogPage, CommandPenalty,
    CommandRun, LoggedCommand, StartRefusal,
};
pub use consistency::EntryConsistency;
pub use db::{Database, DbError};
pub use device_pins::{DevicePin, KnownDevice, PortDevice, UsbIdentity};
pub use drivers::{Driver, DriverId, DriverInput, DriverName};
pub use entrants::EntrantInput;
pub use evening::{
    Evening, EveningDay, EveningError, EveningId, EveningRound, EveningRun, EveningSection,
    EveningSeries, EveningStatus, EveningTemplate, EveningTemplateId, EveningTemplateInput,
    MAX_EVENING_NAME_CHARS, MAX_EVENING_SECTIONS, RunEvening, RunEveningSeries, SectionKind,
    SectionStatus, TemplateSection,
};
pub use evening_overview::{
    EVENING_FORMAT, EVENING_VERSION, EveningFile, EveningOverview, OverviewCell,
    OverviewCompetitor, OverviewRow, OverviewSection, evening_csv, evening_overview,
};
pub use evening_plan::{EveningInput, EveningStart, MAX_EVENINGS_AT_ONCE, PlanError};
pub use extension_state::{ApprovedPlugins, ExtensionState, ExtensionStates, PackageState};
pub use extensions::{
    ApprovalOnReplace, BUILTIN_PREFIX, CheckedPackage, EXTENSION_API, EXTENSION_FORMAT,
    EXTENSIONS_FOLDER, ExtensionError, Extensions, FileKind, FontChange, FontFileChange, FontType,
    FontUpload, Invalid as ExtensionInvalid, Kind as ExtensionKind, LayoutChange, LayoutStart,
    LeftBehind, Manifest as ExtensionManifest, Package, PackageFile, PackageTarget,
    Part as ExtensionPart, PartEntry, PartHeader, RESERVED_IDS, Reason as ExtensionReason,
    Removed as RemovedPart, STANDARD_THEME, STANDARD_THEME_NAME, ThemeChange, ThemeEntry,
    ThemeSlot, Uploaded, Withdrawn, is_part_id, is_reserved_id, is_valid_id, part_id,
    split_part_id,
};
pub use foreign_tracks::{
    DayTrack, ForeignTrack, ForeignTrackError, ForeignTrackLogo, ForeignTrackLogos, KnownProfile,
};
pub use identity::{
    ChangedWhere, Item, ItemKind, MAX_VERSIONS, Taken, UuidError, Versions, content_hash,
};
pub use journal::JournalWrite;
pub use lanes::LaneAssignment;
pub use melodies::{
    AudioType, MAX_MELODY_BYTES, MELODIES_FOLDER, Melodies, Melody, MelodyError, MelodyFile,
    TeamMelodies, check_melody,
};
pub use namesakes::{Named, show_needed_years};
pub use overall::{NotWorkedOut, OverallAfter};
pub use photo_image::MAX_PHOTO_EDGE;
pub use photos::{
    CarPhotos, ImageType, MAX_PHOTO_BYTES, Photo, PhotoError, PhotoFile, PhotoOwner, Photos,
    SLIDE_IMAGES_FOLDER, SlideImageId, SlideImages, TrackLogo, TrackLogos,
};
pub use presets::{MAX_PRESET_NAME_CHARS, MAX_PRESET_SETTINGS_BYTES, Preset, PresetInput};
pub use profile::{
    BEPFE_MAX_PINS, BepfeLight, BepfeRelays, ButtonAction, ButtonKind, CARRERA_CU_LANES,
    CARRERA_CU_TIMING_POINTS, ChangePlan, ChangeProcedure, ChangeRule, ControllerChoice,
    ControllerKey, ControllerKind, Corner, DEFAULT_START_BUTTON_HOLD, DeviceId, DeviceProfile,
    DriverChangeSettings, FalseStart, Grid, GroupSeedingFile, InputPin, KeyButton, LED_BAUDS,
    LED_BRIGHTNESS, LampOutput, LaneProfile, LaneRefuel, LaneRotationFile, LedLight, LedShape,
    LengthOf, Lengths, Level, LightType, MAX_AMBERS, MAX_DEVICES, MAX_INPUT, MAX_LANES, MAX_LEDS,
    MAX_OUTPUT, MAX_RED_LIGHTS, MAX_START_BUTTON_HOLD, MAX_START_LIGHTS, MAX_TIMING_POINTS,
    MIN_START_BUTTON_HOLD, MeetingFormatFile, MiniLength, MiniRace, NamedPenalty, OSRP_TCP_PORT,
    OnFailure, OsrpTarget, OutputPin, PenaltySettings, PitExcess, PitLimit, PitMinimum,
    PitStopSettings, PracticeSettings, ProfileError, QualifyingSettings, QualifyingStyle,
    RPI_GPIO_PINS, RaceProfile, RuleBreach, RunLength, SIMULATOR_LANES, SimulatorOptions,
    SpeedTrap, StartLight, StartLightSettings, StartMode, TRACK_FORMAT_VERSION, TimingPoint,
    TrackButton, TrackProfile, WLED_BAUDS, rain_grid_of, relay_power,
};
pub use profile_dir::{Problem, ProfileDir, ProfileKind, Profiles, SaveError, is_safe_id};
pub use record::{Invalid, RecordError};
pub use records::{
    GhostLap, GhostLaps, RecordLap, TrackRecords, ghost_laps, track_record, track_records,
};
pub use result_bounds::{
    MAX_ENTRY_RUNS, MAX_QUALIFYING_RUNS, MAX_RESULT_LAPS, foreign_result_fits, read_document,
};
pub use result_corrections::{ResultCorrection, ResultCorrectionError, ResultCorrectionKind};
pub use result_import::{ForeignDriver, ImportMap, MAX_RESULT_ENTRIES, foreign_drivers, localize};
pub use result_track::{
    FOREIGN_TRACK, MAX_RESULT_LANE_NAME_CHARS, OwnTracks, ResultLane, ResultTrack, SharedTracks,
};
pub use results::{
    PassStatus, PenaltySource, PenaltyTarget, RESULT_FORMAT, RESULT_VERSION, RaceResult,
    RefuelPlace, ResultBracket, ResultCar, ResultDevice, ResultDriver, ResultDriverChange,
    ResultDuel, ResultDuelSide, ResultEntry, ResultEvent, ResultEventKind, ResultFuelGauge,
    ResultGauges, ResultHeat, ResultId, ResultKind, ResultKnockout, ResultLapLevel,
    ResultLapTiming, ResultLength, ResultLevel, ResultLevels, ResultPenalty, ResultPenaltyError,
    ResultPenaltyKind, ResultPenaltyStatus, ResultPitStop, ResultProfile, ResultRain,
    ResultRanking, ResultRefuel, ResultRound, ResultRun, ResultSharedPlace, ResultTeam,
    ResultTimedLap, ResultTireChange, ResultTireGauge, ResultTires, SavedResult, TireKind,
    UnreadResults, titled_csv, utc_timestamp,
};
pub use roster_file::{
    CARS_FORMAT, CARS_VERSION, CarsFile, DRIVERS_FORMAT, DRIVERS_VERSION, DriverChoice,
    DriversFile, ImportCounts, ImportError, Match, OLDEST_DRIVERS_VERSION, Replace, RosterCar,
    RosterDriver, RosterFileError, RosterPhoto, same_name,
};
pub use run_names::{MAX_RUN_NAME_CHARS, checked_run_name, run_name_slug};
pub use scale::{SCALES, valid_scale};
pub use series::{
    Assignment, BUILTIN_SCHEMES, MAX_DROP_RESULTS, MAX_POINTS, MAX_SCHEME_PLACES,
    MAX_SERIES_NAME_CHARS, PointsScheme, RoundId, RoundInput, RoundSlot, SchemeId, SchemeTemplate,
    Series, SeriesError, SeriesId, SeriesInput, SeriesKind, SeriesRound, TieBreak, entrants_fit,
    fits, valid_date,
};
pub use series_file::{SERIES_FORMAT, SERIES_VERSION, SeriesFile, series_csv};
pub use series_table::{
    Cell as SeriesCell, Competitor, Row as SeriesRow, Table as SeriesTable, competitor_of,
    series_table,
};
pub use settings::{
    Appearance, BrowserStart, BrowserTarget, OUTLIER_PERCENTS, SpeechOutput, SpeechSettings,
};
pub use signups::{
    DEFAULT_SIGNUP_HOURS, Decision, KEEP_DECIDED_S, MAX_SIGNUP_HOURS, MAX_SIGNUP_NAME_CHARS,
    MAX_SIGNUP_SPOKEN_CHARS, SIGNUP_PHOTOS_FOLDER, Signup, SignupCar, SignupDesk, SignupError,
    SignupId, SignupInput, SignupInvalid, SignupPhoto, SignupPhotos, SignupState, Wifi,
};
pub use slideshow::{
    Highlight, HighlightKind, MAX_SLIDE_IMAGES, PodiumPlace, RECENT_RESULTS, RecentResult,
    SLIDE_SECONDS, SlideChoice, SlideKind, SlideshowProblem, SlideshowSettings, WAIT_SECONDS,
    highlights, period_starts, recent_results,
};
pub use speech_entries::{SpeechEntriesProblem, SpeechEntry, SpeechEntryKind};
pub use statistics::{
    BestLap, CarRow, CarStatistics, CarUse, DriverRow, DriverStatistics, DriverUse, Duel, Figures,
    LapPoint, RunFacts, SpreadPoint, StatTeam, StatisticsFilter, StatisticsOverview, TeamRow,
    TeamStatistics, TeamUse, car_statistics, driver_statistics, duel, last_driven, overview,
    run_facts, team_statistics, utc_instant, with_practice,
};
pub use svg::SvgError;
pub use teams::{Team, TeamId, TeamInput};
pub use temporary_files::{TemporaryFiles, remove_temporary_files};
pub use theme::ThemeFile;
pub use update_backup::{
    PendingMigrations, UPDATE_BACKUPS_KEPT, UpdateBackup, UpdateBackupError, pending_migrations,
    prune_update_backups, write_update_backup,
};
pub use users::{Role, User, UserError};
pub use uuids::{Uuid, new_uuid, parse_uuid};
