//! Files uploaded in one request and used in later ones: each upload in a
//! folder of its own below the data folder, deleted once it was not used
//! for a while and at the next start of the service.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use slotpilot_core::LockExt;
use tempfile::TempDir;

use crate::bytes::{hex, random_bytes};

/// How long an upload stays after it was last used.
pub const KEPT_FOR: Duration = Duration::from_secs(60 * 60);

/// Uploads of a kind kept at once; the one not used for longest goes for a
/// new one.
const MAX_UPLOADS: usize = 4;

/// Uploads of one kind; `T` is what is known of the files of each.
pub struct Uploads<T> {
    folder: Arc<PathBuf>,
    kept_for: Duration,
    uploads: Arc<Mutex<HashMap<String, Arc<Upload<T>>>>>,
}

impl<T> Clone for Uploads<T> {
    fn clone(&self) -> Self {
        Self {
            folder: self.folder.clone(),
            kept_for: self.kept_for,
            uploads: self.uploads.clone(),
        }
    }
}

impl<T> Uploads<T> {
    /// Uploads in `folder`, which no backup has; what an earlier start left
    /// there goes.
    pub fn new(folder: PathBuf, kept_for: Duration) -> Self {
        if let Err(error) = fs::remove_dir_all(&folder)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!("cannot clear {}: {error}", folder.display());
        }
        Self {
            folder: Arc::new(folder),
            kept_for,
            uploads: Arc::default(),
        }
    }

    /// An empty folder for the files of a new upload.
    pub fn folder(&self) -> io::Result<TempDir> {
        fs::create_dir_all(&*self.folder)?;
        tempfile::Builder::new()
            .prefix("upload-")
            .tempdir_in(&*self.folder)
    }

    /// Keeps the files in `dir` as an upload; `content` is known of them.
    pub fn keep(&self, dir: TempDir, content: T) -> Arc<Upload<T>> {
        let upload = Arc::new(Upload {
            id: hex(&random_bytes::<16>()),
            content,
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
        upload
    }

    /// The upload `id`, which counts as used now.
    pub fn get(&self, id: &str) -> Option<Arc<Upload<T>>> {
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
    pub fn expires_at(&self, upload: &Upload<T>) -> SystemTime {
        upload.used.lock_or_recover().1 + self.kept_for
    }
}

pub struct Upload<T> {
    pub id: String,
    content: T,
    used: Mutex<(Instant, SystemTime)>,
    /// Goes last: with it the files.
    dir: TempDir,
}

impl<T> Upload<T> {
    fn last_used(&self) -> Instant {
        self.used.lock_or_recover().0
    }

    /// The folder of its files.
    pub fn dir(&self) -> &Path {
        self.dir.path()
    }

    /// An unnamed file to receive one in, beside those kept.
    pub fn receiver(&self) -> io::Result<File> {
        tempfile::tempfile_in(self.dir())
    }
}

impl<T> Deref for Upload<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.content
    }
}
