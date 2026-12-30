//! The files uploaded for a data import, and what was read of them.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::ops::Deref;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use slotpilot_core::LockExt;
use slotpilot_import::{Fit, ImportError, Limits, Model, Source, detect, format, read};

use crate::uploads::{KEPT_FOR, Uploads};

/// Below the data folder.
const FOLDER: &str = "import-uploads";

pub type Upload = crate::uploads::Upload<SourceFiles>;

#[derive(Clone)]
pub struct ImportUploads {
    uploads: Uploads<SourceFiles>,
    pub limits: Limits,
}

impl ImportUploads {
    /// Uploads below `data_dir`.
    pub fn new(data_dir: &Path) -> Self {
        Self::with(data_dir, Limits::default(), KEPT_FOR)
    }

    pub fn with(data_dir: &Path, limits: Limits, kept_for: Duration) -> Self {
        Self {
            uploads: Uploads::new(data_dir.join(FOLDER), kept_for),
            limits,
        }
    }

    /// A new upload, still empty.
    pub fn create(&self) -> io::Result<Arc<Upload>> {
        let dir = self.folder()?;
        let files = SourceFiles {
            source: Mutex::new(Source::new(dir.path(), self.limits)),
            models: Mutex::default(),
        };
        Ok(self.keep(dir, files))
    }
}

impl Deref for ImportUploads {
    type Target = Uploads<SourceFiles>;

    fn deref(&self) -> &Self::Target {
        &self.uploads
    }
}

/// The files of an upload.
pub struct SourceFiles {
    source: Mutex<Source>,
    /// What was read of it, by the id of the format.
    models: Mutex<HashMap<&'static str, Arc<Model>>>,
}

impl SourceFiles {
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
