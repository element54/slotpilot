//! Firmware updates of the OSRP device of the chosen track profile: what an
//! image file says about itself, and the update as a job of its own that
//! the controller page follows.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use slotpilot_cc_osrp::auth::Key;
use slotpilot_cc_osrp::device::Guard;
use slotpilot_cc_osrp::{OsrpController, RequestError, SettingsError, UpdateProgress, message};
use slotpilot_store::Database;
use utoipa::ToSchema;

use crate::connector::Link;

/// Where the device updated is found again, after a break or its restart:
/// the service's connection, or a session with a device found.
pub type Source = Arc<dyn Fn() -> Option<Arc<OsrpController>> + Send + Sync>;

/// The device of the chosen track profile, while it is connected.
pub fn link_source(link: Link) -> Source {
    Arc::new(move || link.osrp())
}

/// The largest image the service takes.
pub const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
/// How often an update is begun again after the connection broke.
const ATTEMPTS: usize = 3;
/// How long to wait for the device to be connected again.
#[cfg(not(test))]
const RECONNECT_WAIT: Duration = Duration::from_secs(90);
#[cfg(test)]
const RECONNECT_WAIT: Duration = Duration::from_secs(5);
/// How long a device may run a new firmware on trial in a good session
/// before it must have kept it (section 8: at the latest after 60 s of a
/// session with lines that count every second); a device still on trial
/// then does not keep it as it should, and the service stops waiting.
#[cfg(not(test))]
const TRIAL_LIMIT: Duration = Duration::from_secs(60);
#[cfg(test)]
const TRIAL_LIMIT: Duration = Duration::from_millis(1_500);
/// How often the device is asked (`INFO`) whether it kept the firmware.
#[cfg(not(test))]
const TRIAL_POLL: Duration = Duration::from_secs(1);
#[cfg(test)]
const TRIAL_POLL: Duration = Duration::from_millis(50);
/// How long `INFO` may take.
const INFO_WAIT: Duration = Duration::from_secs(2);

/// What an image file says about itself, where it can be read: an ESP-IDF
/// application image names its chip, its version and its project; an image
/// of the OSC firmware (ESP32, Raspberry Pi Pico 2, Arduino Due) carries a
/// mark with its board and version.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = FirmwareImage)]
pub struct ImageInfo {
    /// The image's firmware version, if the image says.
    #[schema(required = true)]
    pub version: Option<String>,
    /// The name of the firmware's project, if the image says.
    #[schema(required = true)]
    pub project: Option<String>,
    /// The chip it is built for, e.g. `esp32s3`, if the image says.
    #[schema(required = true)]
    pub chip: Option<String>,
    /// The board it is built for, as the device names its board, if the
    /// image carries the OSC firmware's image mark.
    #[schema(required = true)]
    pub board: Option<String>,
    /// For an image of the Arduino Due: whether it can be sent as an
    /// update (linked for the update, its reset vector below the second
    /// flash bank) rather than flashed by cable only; `null` for other
    /// boards.
    #[schema(required = true)]
    pub update_image: Option<bool>,
}

/// The OSC firmware's image mark, anywhere in an image (once): these 16
/// bytes, then the board as `HELLO` names it and the firmware version, 16
/// bytes each, zero-padded.
const IMAGE_MARK: &[u8; 16] = b"\x7fOSC image mark\x02";
/// The board the Arduino Due names itself.
const DUE_BOARD: &str = "arduino-due";
/// Where the Arduino Due's second flash bank begins: an image for an
/// update is linked below it (at 0), one for the cable at it.
const DUE_SECOND_BANK: u32 = 0x8_0000;

/// A text field of `len` bytes at `at`, cut at its first zero byte.
fn text_at(bytes: &[u8], at: usize, len: usize) -> Option<String> {
    let field = bytes.get(at..at + len)?;
    let end = field.iter().position(|&b| b == 0).unwrap_or(len);
    let text = std::str::from_utf8(&field[..end]).ok()?.trim();
    (!text.is_empty() && text.chars().all(|c| !c.is_control())).then(|| text.to_owned())
}

/// The board and the version the image mark in `bytes` names, if the
/// image holds the mark exactly once (several cannot be told apart).
fn image_mark(bytes: &[u8]) -> Option<(Option<String>, Option<String>)> {
    let mut found = bytes
        .windows(IMAGE_MARK.len())
        .enumerate()
        .filter(|(_, window)| *window == IMAGE_MARK)
        .map(|(at, _)| at);
    let at = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let field = |n: usize| text_at(bytes, at + IMAGE_MARK.len() * n, IMAGE_MARK.len());
    Some((field(1), field(2)))
}

/// What `bytes` say about themselves.
pub fn inspect(bytes: &[u8]) -> ImageInfo {
    // ESP-IDF: image header (magic 0xE9, chip id at 12), the first
    // segment's header, then the application description (magic
    // 0xABCD5432) with the version at 48 and the project at 80.
    if bytes.first() != Some(&0xE9) || bytes.len() < 112 {
        let Some((board, version)) = image_mark(bytes) else {
            return ImageInfo::default();
        };
        // The Due starts at its reset vector, the second word of the
        // vector table the image begins with.
        let update_image = (board.as_deref() == Some(DUE_BOARD)).then(|| {
            bytes
                .get(4..8)
                .and_then(|word| <[u8; 4]>::try_from(word).ok())
                .is_some_and(|word| u32::from_le_bytes(word) < DUE_SECOND_BANK)
        });
        return ImageInfo {
            board,
            version,
            update_image,
            ..ImageInfo::default()
        };
    }
    let chip = match u16::from_le_bytes([bytes[12], bytes[13]]) {
        0 => Some("esp32"),
        2 => Some("esp32s2"),
        5 => Some("esp32c3"),
        9 => Some("esp32s3"),
        12 => Some("esp32c2"),
        13 => Some("esp32c6"),
        16 => Some("esp32h2"),
        _ => None,
    }
    .map(str::to_owned);
    let described = bytes[32..36] == 0xABCD_5432u32.to_le_bytes();
    let (board, marked_version) = image_mark(bytes).unwrap_or_default();
    ImageInfo {
        version: described
            .then(|| text_at(bytes, 48, 32))
            .flatten()
            .or(marked_version),
        project: described.then(|| text_at(bytes, 80, 32)).flatten(),
        chip,
        board,
        update_image: None,
    }
}

/// The variant of an ESP32 named in `text` (`s3` in `esp32-s3`,
/// `esp32-s3-8di-8ro`), empty for the plain ESP32; `None` if no
/// ESP32 is named.
fn esp32_variant(text: &str) -> Option<String> {
    let simple: String = text
        .to_ascii_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let at = simple.find("esp32")? + "esp32".len();
    let rest = &simple[at..];
    let variant: String = rest.chars().take(2).collect();
    let known = ["s2", "s3", "c2", "c3", "c5", "c6", "h2", "p4"];
    Some(if known.contains(&variant.as_str()) {
        variant
    } else {
        String::new()
    })
}

/// Whether `image` is made for a device on `board`: its image mark must
/// name the board; without one, an ESP-IDF image's chip must be the
/// board's. `None` if it cannot be told.
pub fn fits_board(image: &ImageInfo, board: &str) -> Option<bool> {
    if let Some(marked) = &image.board {
        return Some(marked == board);
    }
    let chip = esp32_variant(image.chip.as_deref()?)?;
    Some(esp32_variant(board).is_some_and(|variant| variant == chip))
}

/// How a firmware update stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpdateState {
    /// None ran yet.
    Idle,
    Running,
    /// The device came back with the new image and runs it on trial: it
    /// keeps it once held for 30 s without a break; nothing starts
    /// meanwhile.
    Confirming,
    /// The device took the image, came back and kept it.
    Done,
    Failed,
}

/// A firmware update, as the controller page follows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = FirmwareUpdate)]
pub struct UpdateStatus {
    pub state: UpdateState,
    /// The device updated.
    #[schema(required = true)]
    pub uid: Option<String>,
    /// Bytes sent of the image in this attempt, and in all.
    pub sent: u64,
    pub total: u64,
    /// The attempt under way, from 1; one begins again from the start
    /// after the connection broke.
    pub attempt: u32,
    /// The firmware before, as the device said.
    #[schema(required = true)]
    pub firmware_before: Option<String>,
    /// The version of the image: its own where it says, else as the
    /// file's name says.
    #[schema(required = true)]
    pub version: Option<String>,
    /// The firmware the device reports after its restart.
    #[schema(required = true)]
    pub firmware_after: Option<String>,
    /// Why it failed: `update_failed` (the device found the image broken),
    /// `rolled_back` (it came back with the firmware before the image's,
    /// or restarted while it ran the new one on trial, so it went back to
    /// the old one), `device_has_key` (it has another key),
    /// `device_has_no_key`, `not_in_setup`, `too_large`, `not_connected`
    /// (it did not come back), `device_refused`, `interrupted` (the
    /// service stopped while it sent the image), `not_kept` (still on
    /// trial after 60 s of a good session: the device does not keep it as
    /// it should; a restart now would bring back the firmware before),
    /// `on_trial` (the device refused the update while the firmware it
    /// runs is still on trial).
    #[schema(required = true)]
    pub error: Option<String>,
    /// Done, but worth a look: `firmware_unchanged` (it reports the same
    /// firmware as before, as after an image of the same version), or
    /// `other_version` (it reports another than the image's).
    #[schema(required = true)]
    pub warning: Option<String>,
    /// The device's own words, if any.
    #[schema(required = true)]
    pub detail: Option<String>,
}

impl Default for UpdateStatus {
    fn default() -> UpdateStatus {
        UpdateStatus {
            state: UpdateState::Idle,
            uid: None,
            sent: 0,
            total: 0,
            attempt: 0,
            firmware_before: None,
            version: None,
            firmware_after: None,
            error: None,
            warning: None,
            detail: None,
        }
    }
}

/// How far an update came, as kept in the database so that a restart of
/// the service neither loses it nor leaves a device on trial unheld.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    /// The image is being sent; it cannot go on without it.
    Sending,
    /// `APPLY` is about to go out: the device may restart with the image,
    /// or not if it never got there.
    Applying,
    /// `APPLY` went out: the device restarts with the image.
    Applied,
    /// The device came back with the image and runs it on trial.
    Trial,
    /// Over: done or failed.
    Over,
}

/// The versions an update is judged by.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Versions {
    /// The version the image itself says.
    image: Option<String>,
    /// The version the file's name says, used only without one in the
    /// image: never enough to call an update rolled back.
    named: Option<String>,
}

impl Versions {
    /// The version the update goes by: the image's own, else the name's.
    fn version(&self) -> Option<&str> {
        self.image.as_deref().or(self.named.as_deref())
    }
}

/// An update as kept in the database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    status: UpdateStatus,
    phase: Phase,
    /// The device's `boot` before `APPLY` (applied) or of the start on
    /// trial (trial).
    boot: Option<String>,
    versions: Versions,
    /// The device found that is updated (its link), `None` for the track
    /// profile's.
    target: Option<String>,
}

/// Where an update stands beyond what the page sees.
#[derive(Debug, Clone)]
struct Progress {
    phase: Phase,
    boot: Option<String>,
    versions: Versions,
    target: Option<String>,
}

impl Default for Progress {
    fn default() -> Progress {
        Progress {
            phase: Phase::Over,
            boot: None,
            versions: Versions::default(),
            target: None,
        }
    }
}

/// The firmware update of the service: one at a time, kept in the
/// database (if given) at each step.
#[derive(Clone, Default)]
pub struct FirmwareUpdates {
    status: Arc<Mutex<UpdateStatus>>,
    progress: Arc<Mutex<Progress>>,
    /// Set while one runs, for the race, which starts nothing meanwhile.
    running: Arc<AtomicBool>,
    db: Option<Arc<Mutex<Database>>>,
}

/// What an update needs.
pub struct UpdateJob {
    pub image: Vec<u8>,
    /// The version the image itself says.
    pub image_version: Option<String>,
    /// The version the file's name says, used only without one in the
    /// image: never enough to call an update rolled back.
    pub named_version: Option<String>,
    /// The keys the device may have: the kept one, then one on its way.
    pub keys: Vec<Key>,
    /// Hears the key the device turned out to have.
    pub key_found: Box<dyn Fn(&Key) + Send>,
    /// Asked right before each command goes out: in setup.
    pub guard: Guard,
}

/// Marks the update over as failed unless it ended otherwise, also when
/// its thread panics.
struct Ending<'a>(&'a FirmwareUpdates);

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        let unfinished = {
            let status = self.0.lock();
            matches!(status.state, UpdateState::Running | UpdateState::Confirming)
        };
        if unfinished {
            self.0
                .fail("device_refused", Some("the update stopped".into()));
        }
        self.0.running.store(false, Ordering::SeqCst);
    }
}

impl UpdateJob {
    fn versions(&self) -> Versions {
        Versions {
            image: self.image_version.clone(),
            named: self.named_version.clone(),
        }
    }
}

impl FirmwareUpdates {
    fn lock(&self) -> MutexGuard<'_, UpdateStatus> {
        self.status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn status(&self) -> UpdateStatus {
        self.lock().clone()
    }

    pub fn running(&self) -> bool {
        matches!(
            self.lock().state,
            UpdateState::Running | UpdateState::Confirming
        )
    }

    /// Shares the flag that says whether an update runs, e.g. with the
    /// race (`App::firmware_updating`), and keeps each update in `db`.
    /// The update kept there from before a restart is shown again: one
    /// that was sending its image as `interrupted`, since the image is
    /// gone; one whose image was applied goes on (`resume`).
    pub fn new(running: Arc<AtomicBool>, db: Arc<Mutex<Database>>) -> FirmwareUpdates {
        let kept = {
            let db = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            db.firmware_update().unwrap_or_else(|error| {
                tracing::error!("{error}");
                None
            })
        };
        let updates = FirmwareUpdates {
            status: Arc::default(),
            progress: Arc::default(),
            running,
            db: Some(db),
        };
        let Some(kept) = kept else {
            return updates;
        };
        let kept: Kept = match serde_json::from_str(&kept) {
            Ok(kept) => kept,
            Err(error) => {
                tracing::warn!("the firmware update kept cannot be read: {error}");
                return updates;
            }
        };
        *updates.lock() = kept.status;
        *updates.progress() = Progress {
            phase: kept.phase,
            boot: kept.boot,
            versions: kept.versions,
            target: kept.target,
        };
        match kept.phase {
            Phase::Sending => {
                tracing::warn!("the service stopped while it sent a firmware image");
                updates.fail("interrupted", None);
            }
            Phase::Applying | Phase::Applied | Phase::Trial => {
                // Goes on once `resume` is called; nothing starts meanwhile.
                updates.running.store(true, Ordering::SeqCst);
            }
            Phase::Over => {}
        }
        updates
    }

    /// Writes the update to the database, if there is one.
    fn keep(&self) {
        let Some(db) = &self.db else {
            return;
        };
        let progress = self.progress().clone();
        let kept = Kept {
            status: self.status(),
            phase: progress.phase,
            boot: progress.boot,
            versions: progress.versions,
            target: progress.target,
        };
        let json = match serde_json::to_string(&kept) {
            Ok(json) => json,
            Err(error) => return tracing::error!("{error}"),
        };
        let mut db = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Err(error) = db.set_firmware_update(&json) {
            tracing::error!("cannot keep the firmware update: {error}");
        }
    }

    /// Sets how far the update came and keeps it.
    fn reach(&self, phase: Phase, boot: Option<String>) {
        {
            let mut progress = self.progress();
            progress.phase = phase;
            progress.boot = boot;
        }
        self.keep();
    }

    /// Goes on with an update whose image a device took before the
    /// service restarted: waits for the device to come back (where
    /// `source_of` finds the device the update was for, by its link if it
    /// was a device found) and holds it on trial until it keeps the image.
    /// Nothing happens if there is none.
    pub fn resume(&self, source_of: impl FnOnce(Option<&str>) -> Source) {
        let (phase, boot, versions, target) = {
            let progress = self.progress();
            (
                progress.phase,
                progress.boot.clone(),
                progress.versions.clone(),
                progress.target.clone(),
            )
        };
        let source = source_of(target.as_deref());
        if !matches!(phase, Phase::Applying | Phase::Applied | Phase::Trial) || !self.running() {
            return;
        }
        let (uid, before) = {
            let status = self.lock();
            (
                status.uid.clone().unwrap_or_default(),
                status.firmware_before.clone().unwrap_or_default(),
            )
        };
        tracing::info!("OSRP device {uid}: going on with its firmware update");
        self.running.store(true, Ordering::SeqCst);
        let updates = self.clone();
        let spawned = thread::Builder::new()
            .name("osrp-update".into())
            .spawn(move || {
                let _ending = Ending(&updates);
                match phase {
                    Phase::Applying => {
                        updates.after_applying(&source, &uid, &before, &versions, boot.as_deref());
                    }
                    Phase::Applied => {
                        updates.after_apply(&source, &uid, &before, &versions, boot.as_deref());
                    }
                    _ => updates.on_trial(&source, &uid, &before, &versions, boot.as_deref()),
                }
            });
        if spawned.is_err() {
            drop(Ending(self));
        }
    }

    /// Begins updating `device` on a thread of its own; `false` if one runs
    /// already. If the connection breaks, the update begins again from the
    /// start on the device connected anew, up to three times.
    /// `target` is the link of a device found, `None` for the track
    /// profile's; kept so that a restart of the service finds it again.
    pub fn start(
        &self,
        source: Source,
        target: Option<String>,
        device: Arc<OsrpController>,
        job: UpdateJob,
    ) -> bool {
        {
            let mut status = self.lock();
            if matches!(status.state, UpdateState::Running | UpdateState::Confirming) {
                return false;
            }
            let hello = device.hello();
            *status = UpdateStatus {
                state: UpdateState::Running,
                uid: Some(hello.uid.clone()),
                total: job.image.len() as u64,
                firmware_before: Some(hello.firmware.clone()),
                version: job.versions().version().map(str::to_owned),
                ..UpdateStatus::default()
            };
        }
        {
            let mut progress = self.progress();
            progress.versions = job.versions();
            progress.target = target;
        }
        self.reach(Phase::Sending, None);
        self.running.store(true, Ordering::SeqCst);
        let updates = self.clone();
        let spawned = thread::Builder::new()
            .name("osrp-update".into())
            .spawn(move || {
                let _ending = Ending(&updates);
                updates.run(&source, device, &job);
            });
        if spawned.is_err() {
            // Nothing runs: no update counts as running.
            drop(Ending(self));
        }
        spawned.is_ok()
    }

    /// The update with the first of the keys the device has.
    fn update_with_keys(
        &self,
        device: &OsrpController,
        job: &UpdateJob,
    ) -> Result<(), SettingsError> {
        let mut result = Err(SettingsError::NoKey);
        for key in &job.keys {
            result = device.update(
                &job.image,
                job.versions().version(),
                key,
                Some(job.guard.clone()),
                &mut |step| match step {
                    UpdateProgress::Sent { sent, .. } => self.lock().sent = sent as u64,
                    // Kept before APPLY goes out: if the service stops
                    // now, the device may come back on the image.
                    UpdateProgress::Applying => {
                        self.reach(Phase::Applying, Some(device.hello().boot));
                    }
                },
            );
            if !matches!(result, Err(SettingsError::DeviceHasKey)) {
                // `UPDATE BEGIN` proved with it was answered `OK`.
                if matches!(result, Ok(()) | Err(SettingsError::ApplyUnanswered)) {
                    (job.key_found)(key);
                }
                break;
            }
        }
        result
    }

    fn run(&self, source: &Source, mut device: Arc<OsrpController>, job: &UpdateJob) {
        let uid = device.hello().uid;
        let before = device.hello().firmware;
        for attempt in 1..=ATTEMPTS {
            {
                let mut status = self.lock();
                status.attempt = attempt as u32;
                status.sent = 0;
            }
            self.keep();
            let boot = device.hello().boot;
            let result = self.update_with_keys(&device, job);
            match result {
                // Applied, or APPLY went out and its answer was lost: the
                // device restarts, so wait for it rather than begin again.
                Ok(()) | Err(SettingsError::ApplyUnanswered) => {
                    tracing::info!("OSRP device {uid}: firmware image applied; it restarts");
                    self.reach(Phase::Applied, Some(boot.clone()));
                    // Gone with the restart; the service connects again.
                    drop(device);
                    return self.after_apply(source, &uid, &before, &job.versions(), Some(&boot));
                }
                Err(SettingsError::Request(RequestError::Closed | RequestError::NoAnswer))
                    if attempt < ATTEMPTS =>
                {
                    tracing::warn!("OSRP device {uid}: connection lost during the update; again");
                    // APPLY never went out: the image is sent anew, and a
                    // restart of the device now is no sign of it.
                    self.reach(Phase::Sending, None);
                    drop(device);
                    match reconnected(source, &uid, None) {
                        Some(again) => device = again,
                        None => return self.fail("not_connected", None),
                    }
                }
                Err(e) => {
                    tracing::warn!("OSRP device {uid}: firmware update failed: {e}");
                    let (code, detail) = match &e {
                        SettingsError::Request(RequestError::Refused(code, text)) => {
                            let code = match code.as_str() {
                                "update_failed" | "too_long" => code.as_str(),
                                // UPDATE BEGIN refused while the firmware
                                // runs on trial (section 8).
                                "busy" => "on_trial",
                                _ => "device_refused",
                            };
                            (code.to_owned(), text.clone().or(Some(e.to_string())))
                        }
                        SettingsError::Request(RequestError::NotNow) => {
                            ("not_in_setup".to_owned(), None)
                        }
                        SettingsError::Request(_) => ("not_connected".to_owned(), None),
                        SettingsError::DeviceHasKey => ("device_has_key".to_owned(), None),
                        SettingsError::DeviceHasNoKey => ("device_has_no_key".to_owned(), None),
                        SettingsError::TooLarge { .. } => ("too_large".to_owned(), None),
                        _ => ("device_refused".to_owned(), Some(e.to_string())),
                    };
                    return self.fail(&code, detail);
                }
            }
        }
    }

    /// Waits for the device to come back after `APPLY` (with another
    /// `boot` than `boot`, if known) and holds it on trial.
    fn after_apply(
        &self,
        source: &Source,
        uid: &str,
        before: &str,
        versions: &Versions,
        boot: Option<&str>,
    ) {
        let Some(device) = reconnected(source, uid, boot) else {
            return self.fail("not_connected", None);
        };
        let firmware = device.hello().firmware;
        tracing::info!("OSRP device {uid}: back with firmware {firmware}");
        self.lock().firmware_after = Some(firmware.clone());
        // Back with the old firmware at once: the image did not start.
        if versions
            .image
            .as_ref()
            .is_some_and(|version| *version != firmware && firmware == before)
        {
            return self.fail("rolled_back", None);
        }
        // Kept at once (the device has no trial, or kept it already).
        if !device.hello().trial {
            return self.judge(before, versions, firmware);
        }
        self.lock().state = UpdateState::Confirming;
        let trial = device.hello().boot;
        self.reach(Phase::Trial, Some(trial.clone()));
        match self.hold(source, uid, device) {
            Ok(firmware) => self.judge(before, versions, firmware),
            Err(code) => self.fail(code, None),
        }
    }

    /// Goes on, after the service restarted, with an update whose `APPLY`
    /// was about to go out when the device started as `boot`: a device
    /// that started anew took it and goes on as after `APPLY`; one still
    /// on the same start never got it (`interrupted`).
    fn after_applying(
        &self,
        source: &Source,
        uid: &str,
        before: &str,
        versions: &Versions,
        boot: Option<&str>,
    ) {
        let Some(device) = reconnected(source, uid, None) else {
            return self.fail("not_connected", None);
        };
        if boot.is_some_and(|boot| device.hello().boot == boot) {
            tracing::warn!("OSRP device {uid}: the service stopped before APPLY went out");
            return self.fail("interrupted", None);
        }
        drop(device);
        self.after_apply(source, uid, before, versions, boot);
    }

    /// Goes on with a device on trial since the start `trial`, after the
    /// service restarted: a device started anew meanwhile runs whatever it
    /// kept, which is judged as it is; else it is held until it keeps the
    /// image.
    fn on_trial(
        &self,
        source: &Source,
        uid: &str,
        before: &str,
        versions: &Versions,
        trial: Option<&str>,
    ) {
        let Some(device) = reconnected(source, uid, None) else {
            return self.fail("not_connected", None);
        };
        let hello = device.hello();
        if trial.is_some_and(|trial| hello.boot != trial) {
            // Restarted: the image runs only if it was kept before.
            return self.judge(before, versions, hello.firmware);
        }
        self.lock().state = UpdateState::Confirming;
        self.keep();
        match self.hold(source, uid, device) {
            Ok(firmware) => self.judge(before, versions, firmware),
            Err(code) => self.fail(code, None),
        }
    }

    /// Holds the session with the device on trial (the connection keeps it
    /// with `PING`) and asks `INFO` until it reports `trial=0`: kept, with
    /// the firmware it reports then (section 8). Another `boot` meanwhile
    /// means it restarted and runs the firmware before: `rolled_back`.
    /// Still on trial after `TRIAL_LIMIT` of a session without a break (a
    /// break or a resume begins that time again): `not_kept`, the device
    /// does not keep a firmware as it should.
    fn hold(
        &self,
        source: &Source,
        uid: &str,
        device: Arc<OsrpController>,
    ) -> Result<String, &'static str> {
        let boot = device.hello().boot;
        let mut device = device;
        let mut since = Instant::now();
        let mut resumes = device.resumes();
        let restarted = |updates: &FirmwareUpdates, firmware: String| {
            tracing::warn!("OSRP device {uid}: restarted on trial; the old firmware runs");
            updates.lock().firmware_after = Some(firmware);
            Err("rolled_back")
        };
        loop {
            if device.ended().is_some() {
                // Broken: the device's time may begin again once it is back.
                drop(device);
                device = reconnected(source, uid, None).ok_or("not_connected")?;
                if device.hello().boot != boot {
                    return restarted(self, device.hello().firmware);
                }
                resumes = device.resumes();
                since = Instant::now();
            }
            if device.resumes() != resumes {
                resumes = device.resumes();
                since = Instant::now();
            }
            let info = device
                .request(message::Command::Info, INFO_WAIT)
                .ok()
                .and_then(|answer| message::Info::from_fields(&answer.fields).ok());
            if let Some(info) = info {
                if info.boot != boot {
                    return restarted(self, info.firmware);
                }
                if !info.trial {
                    tracing::info!("OSRP device {uid}: kept firmware {}", info.firmware);
                    return Ok(info.firmware);
                }
            }
            if since.elapsed() >= TRIAL_LIMIT {
                tracing::warn!(
                    "OSRP device {uid}: still runs the new firmware on trial after {} s of a \
                     good session; it does not keep it as it should",
                    TRIAL_LIMIT.as_secs()
                );
                return Err("not_kept");
            }
            thread::sleep(TRIAL_POLL);
        }
    }

    /// What the firmware the device kept says about the update: with the
    /// image's own version, the firmware before means it did not start
    /// (`rolled_back`) and another one is worth a warning; a version only
    /// from the file's name gives warnings at most, since the name may be
    /// wrong.
    fn judge(&self, before: &str, versions: &Versions, after: String) {
        {
            let mut status = self.lock();
            status.firmware_after = Some(after.clone());
            status.state = UpdateState::Done;
            match (&versions.image, &versions.named) {
                (Some(version), _) if after == *version => {}
                (Some(_), _) if after == before => {
                    status.state = UpdateState::Failed;
                    status.error = Some("rolled_back".into());
                }
                (Some(_), _) => status.warning = Some("other_version".into()),
                (None, _) if after == before => {
                    status.warning = Some("firmware_unchanged".into());
                }
                (None, Some(named)) if after != *named => {
                    status.warning = Some("other_version".into());
                }
                (None, _) => {}
            }
        }
        self.reach(Phase::Over, None);
    }

    fn fail(&self, code: &str, detail: Option<String>) {
        {
            let mut status = self.lock();
            status.state = UpdateState::Failed;
            status.error = Some(code.to_owned());
            status.detail = detail;
        }
        self.reach(Phase::Over, None);
    }
}

/// The device `uid` once connected again, with another `boot` than
/// `before` if given; `None` if it does not come back in time.
fn reconnected(source: &Source, uid: &str, before: Option<&str>) -> Option<Arc<OsrpController>> {
    let until = Instant::now() + RECONNECT_WAIT;
    while Instant::now() < until {
        if let Some(device) = source() {
            let hello = device.hello();
            let restarted = before.is_none_or(|before| hello.boot != before);
            if hello.uid.eq_ignore_ascii_case(uid) && restarted && device.ended().is_none() {
                return Some(device);
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An ESP-IDF image head for `chip_id` with an application
    /// description.
    pub(crate) fn esp_image(chip_id: u16, version: &str, project: &str) -> Vec<u8> {
        let mut bytes = vec![0u8; 256];
        bytes[0] = 0xE9;
        bytes[12..14].copy_from_slice(&chip_id.to_le_bytes());
        bytes[32..36].copy_from_slice(&0xABCD_5432u32.to_le_bytes());
        bytes[48..48 + version.len()].copy_from_slice(version.as_bytes());
        bytes[80..80 + project.len()].copy_from_slice(project.as_bytes());
        bytes
    }

    #[test]
    fn an_esp_idf_image_names_its_chip_version_and_project() {
        assert_eq!(
            inspect(&esp_image(9, "0.3.1", "osc")),
            ImageInfo {
                version: Some("0.3.1".into()),
                project: Some("osc".into()),
                chip: Some("esp32s3".into()),
                board: None,
                update_image: None,
            }
        );
        assert_eq!(
            inspect(&esp_image(5, "", "osc")).chip.as_deref(),
            Some("esp32c3")
        );
        assert_eq!(inspect(&esp_image(5, "", "osc")).version, None);
        // Anything else says nothing.
        assert_eq!(inspect(b"OSRP test image"), ImageInfo::default());
        let mut plain = esp_image(9, "0.3.1", "osc");
        plain[32] = 0;
        assert_eq!(inspect(&plain).version, None);
    }

    fn chip(chip: &str) -> ImageInfo {
        ImageInfo {
            chip: Some(chip.into()),
            ..ImageInfo::default()
        }
    }

    #[test]
    fn the_chip_is_held_against_the_board_exactly() {
        assert_eq!(fits_board(&chip("esp32s3"), "esp32-s3"), Some(true));
        assert_eq!(fits_board(&chip("esp32s3"), "esp32-s3-8di-8ro"), Some(true));
        assert_eq!(fits_board(&chip("esp32c3"), "esp32-s3"), Some(false));
        assert_eq!(fits_board(&chip("esp32"), "esp32-s3"), Some(false));
        assert_eq!(fits_board(&chip("esp32"), "esp32"), Some(true));
        assert_eq!(fits_board(&chip("esp32s3"), "pico2"), Some(false));
        assert_eq!(fits_board(&ImageInfo::default(), "esp32-s3"), None);
    }

    #[test]
    fn the_image_mark_of_an_esp_idf_image_names_the_board() {
        let mut esp = esp_image(9, "0.3.1", "osc");
        esp.extend(marked_image("esp32-s3-8di-8ro", "0.3.1", 0));
        let info = inspect(&esp);
        assert_eq!(info.chip.as_deref(), Some("esp32s3"));
        assert_eq!(info.version.as_deref(), Some("0.3.1"));
        assert_eq!(info.board.as_deref(), Some("esp32-s3-8di-8ro"));
        assert_eq!(info.update_image, None);
        assert_eq!(fits_board(&info, "esp32-s3-8di-8ro"), Some(true));
        assert_eq!(fits_board(&info, "esp32s3"), Some(false));
        // Without an app description the mark's version counts.
        esp[32] = 0;
        assert_eq!(inspect(&esp).version.as_deref(), Some("0.3.1"));
        // Twice: no board.
        let mut twice = esp_image(5, "0.3.1", "osc");
        twice.extend(marked_image("esp32c3", "0.3.1", 0));
        twice.extend(marked_image("esp32c3", "0.3.1", 0));
        assert_eq!(inspect(&twice).board, None);
        assert_eq!(inspect(&twice).chip.as_deref(), Some("esp32c3"));
    }

    /// An image with the OSC firmware's image mark for `board` and
    /// `version`, whose vector table names `reset` as the reset vector.
    pub(crate) fn marked_image(board: &str, version: &str, reset: u32) -> Vec<u8> {
        let mut image = vec![0u8; 64];
        image[0..4].copy_from_slice(&0x2008_8000u32.to_le_bytes());
        image[4..8].copy_from_slice(&reset.to_le_bytes());
        image.extend_from_slice(IMAGE_MARK);
        for text in [board, version] {
            let mut field = [0u8; 16];
            field[..text.len()].copy_from_slice(text.as_bytes());
            image.extend_from_slice(&field);
        }
        image.resize(256, 0x5A);
        image
    }

    #[test]
    fn the_image_mark_names_the_board_and_the_version() {
        let pico = marked_image("pico2w", "0.4.0", 0x1000_0101);
        let info = inspect(&pico);
        assert_eq!(info.board.as_deref(), Some("pico2w"));
        assert_eq!(info.version.as_deref(), Some("0.4.0"));
        assert_eq!(info.update_image, None);
        assert_eq!(fits_board(&info, "pico2"), Some(false));
        assert_eq!(fits_board(&info, "pico2w"), Some(true));
        // Texts of all 16 bytes have no zero at the end.
        let long = inspect(&marked_image("abcdefghijklmnop", "0.4.0-rc.1+abcde", 0));
        assert_eq!(long.board.as_deref(), Some("abcdefghijklmnop"));
        assert_eq!(long.version.as_deref(), Some("0.4.0-rc.1+abcde"));
        // The mark of version 1 is no mark any more.
        let mut old = vec![0u8; 64];
        old.extend_from_slice(b"\x7fOSC image mark\x01pico2w\0\0\0\0\0\0\0\0\0\0");
        assert_eq!(inspect(&old), ImageInfo::default());
        // Twice: which one counts cannot be told.
        let mut twice = marked_image("pico2", "0.4.0", 0);
        twice.extend(marked_image("pico2w", "0.4.0", 0));
        assert_eq!(inspect(&twice), ImageInfo::default());
    }

    #[test]
    fn only_a_due_image_linked_for_the_update_can_be_sent_as_one() {
        let update = inspect(&marked_image("arduino-due", "0.4.0", 0x0000_0151));
        assert_eq!(update.board.as_deref(), Some("arduino-due"));
        assert_eq!(update.update_image, Some(true));
        let cable = inspect(&marked_image("arduino-due", "0.4.0", 0x0008_0151));
        assert_eq!(cable.update_image, Some(false));
    }
}
