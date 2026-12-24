//! The files uploaded for a data import: each upload in a folder of its
//! own below the data folder, deleted once it was not used for a while and
//! at the next start of the service.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use slotpilot_core::LockExt;
use slotpilot_import::{Fit, ImportError, Limits, Model, Source, detect, format, read};
use tempfile::TempDir;

use crate::bytes::{hex, random_bytes};

/// Below the data folder; no backup has it.
const FOLDER: &str = "import-uploads";

/// How long an upload stays after it was last used.
pub const KEPT_FOR: Duration = Duration::from_secs(60 * 60);

/// Uploads kept at once; the one not used for longest goes for a new one.
const MAX_UPLOADS: usize = 4;

#[derive(Clone)]
pub struct ImportUploads {
    folder: Arc<PathBuf>,
    pub limits: Limits,
    kept_for: Duration,
    uploads: Arc<Mutex<HashMap<String, Arc<Upload>>>>,
}

impl ImportUploads {
    /// Uploads below `data_dir`; what an earlier start left goes.
    pub fn new(data_dir: &Path) -> Self {
        Self::with(data_dir, Limits::default(), KEPT_FOR)
    }

    pub fn with(data_dir: &Path, limits: Limits, kept_for: Duration) -> Self {
        let folder = data_dir.join(FOLDER);
        if let Err(error) = fs::remove_dir_all(&folder)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!("cannot clear {}: {error}", folder.display());
        }
        Self {
            folder: Arc::new(folder),
            limits,
            kept_for,
            uploads: Arc::default(),
        }
    }

    pub fn create(&self) -> io::Result<Arc<Upload>> {
        fs::create_dir_all(&*self.folder)?;
        let dir = tempfile::Builder::new()
            .prefix("upload-")
            .tempdir_in(&*self.folder)?;
        let upload = Arc::new(Upload {
            id: hex(&random_bytes::<16>()),
            source: Mutex::new(Source::new(dir.path(), self.limits)),
            models: Mutex::default(),
            used: Mutex::new((Instant::now(), SystemTime::now())),
            dir,
        });
        let mut uploads = self.uploads.lock_or_recover();
        while uploads.len() >= MAX_UPLOADS {
            let oldest = uploads.values().min_by_key(|upload| upload.last_used());
            let Some(oldest) = oldest.map(|upload| upload.id.clone()) else {
                break;
            };
            uploads.remove(&oldest);
        }
        uploads.insert(upload.id.clone(), upload.clone());
        Ok(upload)
    }

    /// The upload `id`, which counts as used now.
    pub fn get(&self, id: &str) -> Option<Arc<Upload>> {
        self.expire();
        let upload = self.uploads.lock_or_recover().get(id).cloned()?;
        *upload.used.lock_or_recover() = (Instant::now(), SystemTime::now());
        Some(upload)
    }

    /// Deletes the upload `id` with its files; says whether it was there.
    pub fn delete(&self, id: &str) -> bool {
        self.uploads.lock_or_recover().remove(id).is_some()
    }

    /// Deletes the uploads not used for a while. One in use right now goes
    /// once that is done.
    pub fn expire(&self) {
        let kept_for = self.kept_for;
        self.uploads
            .lock_or_recover()
            .retain(|_, upload| upload.last_used().elapsed() < kept_for);
    }

    /// When `upload` goes unless it is used again.
    pub fn expires_at(&self, upload: &Upload) -> SystemTime {
        upload.used.lock_or_recover().1 + self.kept_for
    }
}

pub struct Upload {
    pub id: String,
    source: Mutex<Source>,
    /// What was read of it, by the id of the format.
    models: Mutex<HashMap<&'static str, Arc<Model>>>,
    used: Mutex<(Instant, SystemTime)>,
    /// Goes last: with it the files.
    dir: TempDir,
}

impl Upload {
    fn last_used(&self) -> Instant {
        self.used.lock_or_recover().0
    }

    /// An unnamed file to receive one in, beside those kept.
    pub fn receiver(&self) -> io::Result<File> {
        tempfile::tempfile_in(self.dir.path())
    }

    fn changed(&self) -> MutexGuard<'_, Source> {
        let source = self.source.lock_or_recover();
        self.models.lock_or_recover().clear();
        source
    }

    /// Takes in a file as `name`, if a format asks for one of that name.
    pub fn add(&self, name: &str, file: File) -> Result<bool, ImportError> {
        self.changed().add(name, file)
    }

    /// Takes in the files of a ZIP archive a format asks for.
    pub fn add_zip(&self, file: File) -> Result<(), ImportError> {
        self.changed().add_zip(file)
    }

    pub fn fits(&self) -> Vec<Fit> {
        detect(&self.source.lock_or_recover())
    }

    /// What it holds, read as the format `id`; read once.
    pub fn model(&self, id: &str) -> Result<Arc<Model>, ImportError> {
        let format = format(id).ok_or(ImportError::UnknownFormat)?;
        // Held while reading, so nobody adds files or reads it twice.
        let source = self.source.lock_or_recover();
        if let Some(model) = self.models.lock_or_recover().get(format.id) {
            return Ok(model.clone());
        }
        let model = Arc::new(read(format.id, &source)?);
        self.models
            .lock_or_recover()
            .insert(format.id, model.clone());
        Ok(model)
    }
}
