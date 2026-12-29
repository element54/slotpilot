//! Taking over the data of another race program: tried out, applied and
//! taken back, only in setup. Nothing starts while one is applied or taken
//! back; trying one out holds up nothing.

use std::sync::atomic::AtomicUsize;

use slotpilot_import::Model;
use slotpilot_store::data_import::{
    Applied, Choice, DataImportError, ImportFiles, ImportHead, InField, Report, TrialCopy,
};
use slotpilot_store::{Database, IMPORT_BACKUP_PREFIX};

use super::backup::write_named_backup;
use super::*;

/// How far the import under way is, or taking one back.
#[derive(Debug, Default)]
pub struct ImportProgress {
    done: AtomicUsize,
    total: AtomicUsize,
}

/// Why an import was not made or taken back; nothing was changed then.
#[derive(Debug)]
pub enum ImportFailure {
    NotInSetup,
    /// Another one is under way.
    Running,
    Backup(BackupError),
    Import(DataImportError),
}

impl From<DataImportError> for ImportFailure {
    fn from(error: DataImportError) -> Self {
        Self::Import(error)
    }
}

/// Holds the session in setup until it goes away.
struct Held<'a>(&'a App);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0.session().set_importing(false);
    }
}

impl App {
    /// Whether an import or taking one back is under way, and how much of
    /// it is done: results and laps written, and of how many.
    pub fn import_progress(&self) -> (bool, usize, usize) {
        let running = self.session().importing();
        let of = |count: &AtomicUsize| {
            if running {
                count.load(Ordering::Relaxed)
            } else {
                0
            }
        };
        (
            running,
            of(&self.import_progress.done),
            of(&self.import_progress.total),
        )
    }

    /// Holds the session in setup. Taken together with looking whether it
    /// is there, so no start gets in between.
    fn hold_for_import(&self) -> Result<Held<'_>, ImportFailure> {
        let mut session = self.session();
        if session.importing() {
            return Err(ImportFailure::Running);
        }
        if !session.waits_in_setup() {
            return Err(ImportFailure::NotInSetup);
        }
        self.import_progress.done.store(0, Ordering::Relaxed);
        self.import_progress.total.store(0, Ordering::Relaxed);
        session.set_importing(true);
        drop(session);
        Ok(Held(self))
    }

    /// What an import looks at beside the database.
    fn with_import_files<T>(&self, work: impl FnOnce(ImportFiles<'_>) -> T) -> T {
        let (track, race, field) = {
            let session = self.session();
            let (track, race) = session.chosen_profiles();
            let mut field = InField::default();
            for entrant in session.entrant_ids() {
                field.drivers.insert(entrant.driver);
                field.drivers.extend(entrant.co_drivers);
                field.teams.extend(entrant.team);
                field.cars.extend(entrant.car);
            }
            field.cars.extend(session.lane_car_ids().into_values());
            (track.to_owned(), race.to_owned(), field)
        };
        work(ImportFiles {
            profiles: &self.profile_dir,
            photos: self.roster.photos(),
            melodies: self.roster.melodies(),
            chosen: (&track, &race),
            field: &field,
        })
    }

    /// Tries something out on a copy of the database, so that nobody waits
    /// for it: a race starts and runs meanwhile. Not once a run is under
    /// way, whose writes would begin the copy over and over.
    pub(super) fn on_a_copy<T>(
        &self,
        work: impl FnOnce(&Database, ImportFiles<'_>) -> Result<T, DataImportError>,
    ) -> Result<T, ImportFailure> {
        // Laps still waiting would be missing in the copy.
        self.write_laps();
        let file = self.roster.db().file();
        let Some(file) = file else {
            // Only in memory, in tests.
            let done = self.with_import_files(|files| work(&self.roster.db(), files))?;
            return Ok(done);
        };
        let copy = {
            // So that no restore puts another file in its place.
            let _busy = self.backup_lock();
            TrialCopy::take(&file, self.data_dir(), &|| self.waits_in_setup())?
        };
        let copy = copy.ok_or(ImportFailure::NotInSetup)?;
        Ok(self.with_import_files(|files| work(copy.db(), files))?)
    }

    /// What importing each of `choices` of `model` would do.
    pub fn preview_data_import(
        &self,
        model: &Model,
        choices: &[&Choice],
    ) -> Result<Vec<Applied>, ImportFailure> {
        self.on_a_copy(|db, files| {
            let choices = choices.iter();
            choices
                .map(|choice| db.preview_import(model, choice, files))
                .collect()
        })
    }

    /// Imports `choice` of `model`, after a backup.
    pub fn import_data(
        &self,
        model: &Model,
        choice: &Choice,
        head: ImportHead,
        now: SystemTime,
    ) -> Result<Applied, ImportFailure> {
        self.change_by_import(now, |files, backup, progress| {
            let head = ImportHead {
                backup: Some(backup),
                ..head
            };
            let db = self.roster.db();
            db.apply_import(model, choice, &head, files, progress)
        })
    }

    /// What taking the import `id` back would do.
    pub fn preview_import_undo(&self, id: i64) -> Result<Report, ImportFailure> {
        self.on_a_copy(|db, files| db.preview_undo(id, files))
    }

    /// Takes the import `id` back, after a backup.
    pub fn undo_data_import(&self, id: i64, now: SystemTime) -> Result<Report, ImportFailure> {
        self.change_by_import(now, |files, _, progress| {
            self.roster.db().undo_import(id, files, progress)
        })
    }

    /// Does `work` with nothing starting meanwhile and a backup made
    /// before, whose name it is told, and shows what it changed.
    fn change_by_import<T>(
        &self,
        now: SystemTime,
        work: impl FnOnce(ImportFiles<'_>, String, &dyn Fn(usize, usize)) -> Result<T, DataImportError>,
    ) -> Result<T, ImportFailure> {
        let held = self.hold_for_import()?;
        let busy = self.backup_lock();
        let backup = self
            .backup_before_import(now)
            .map_err(ImportFailure::Backup)?;
        let progress = |done, total| {
            self.import_progress.done.store(done, Ordering::Relaxed);
            self.import_progress.total.store(total, Ordering::Relaxed);
        };
        let done = self.with_import_files(|files| work(files, backup, &progress))?;
        drop(busy);
        let _ = self.change_profiles(|_, _| Ok::<_, std::convert::Infallible>(()));
        self.roster_changed();
        drop(held);
        Ok(done)
    }

    /// Writes a backup and returns its name. Without the voices, which no
    /// import touches and restoring it leaves alone.
    fn backup_before_import(&self, now: SystemTime) -> Result<String, BackupError> {
        let copy = self.copy_database()?;
        let path = write_named_backup(self.data_dir(), IMPORT_BACKUP_PREFIX, now, |file| {
            slotpilot_store::write_backup_of(
                self.data_dir(),
                &copy,
                Content { voices: false },
                env!("CARGO_PKG_VERSION"),
                &utc_timestamp(now),
                file,
            )
            .map(drop)
        })?;
        let name = path.file_name().unwrap_or_default();
        Ok(name.to_string_lossy().into_owned())
    }
}
