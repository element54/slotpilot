//! Firmware updates of OSRP devices: what an image file says about
//! itself, and the update as a job of its own that the controller page
//! follows. Updates go only over a serial link (section 8 of the
//! specification).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use slotpilot_cc_osrp::{
    self as osrp, Guard, OsrpController, RequestError, SettingsError, UpdateProgress,
};
use slotpilot_core::LockExt;
use utoipa::ToSchema;

/// The largest image the service takes.
pub const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
/// How often an update is begun again after the connection broke.
const ATTEMPTS: usize = 3;
/// How long to wait for the device to be connected again, e.g. after its
/// restart with the image.
#[cfg(not(test))]
const RECONNECT_WAIT: Duration = Duration::from_secs(90);
#[cfg(test)]
const RECONNECT_WAIT: Duration = Duration::from_secs(60);
/// When the device keeps a firmware on trial: at the first valid line 60 s
/// after its `HELLO` (section 8); the connection sends one every second.
#[cfg(not(test))]
const KEEP_AFTER: Duration = Duration::from_secs(62);
#[cfg(test)]
const KEEP_AFTER: Duration = Duration::from_millis(500);
/// How long to wait for `KEPT` after the device came back on trial; a
/// device still on trial then does not keep it as it should.
#[cfg(not(test))]
const TRIAL_LIMIT: Duration = Duration::from_secs(75);
#[cfg(test)]
const TRIAL_LIMIT: Duration = Duration::from_secs(60);
/// How often the job looks at the connection.
const POLL: Duration = Duration::from_millis(50);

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
    /// The image carries the mark of an OSC firmware that speaks an older
    /// OSRP, which SlotPilot no longer speaks: it is refused.
    pub old_osrp: bool,
}

/// The OSC firmware's image mark, anywhere in an image (once): these 16
/// bytes, then the board as `HELLO` names it and the firmware version, 16
/// bytes each, zero-padded. The last byte is the mark's version: 3 for a
/// firmware of the OSRP without sessions.
const IMAGE_MARK: &[u8; 16] = b"\x7fOSC image mark\x03";
/// The marks of firmwares of an older OSRP (versions 1 and 2), whose
/// images are refused.
const OLD_IMAGE_MARKS: [&[u8; 16]; 2] = [b"\x7fOSC image mark\x01", b"\x7fOSC image mark\x02"];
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

/// Whether `bytes` carry the mark of a firmware of an older OSRP.
fn old_mark(bytes: &[u8]) -> bool {
    bytes
        .windows(IMAGE_MARK.len())
        .any(|window| OLD_IMAGE_MARKS.iter().any(|mark| window == *mark))
}

/// What `bytes` say about themselves.
pub fn inspect(bytes: &[u8]) -> ImageInfo {
    ImageInfo {
        old_osrp: old_mark(bytes),
        ..described(bytes)
    }
}

/// What `bytes` say about themselves, but whether they are old.
fn described(bytes: &[u8]) -> ImageInfo {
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
        old_osrp: false,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpdateState {
    /// None ran yet.
    Idle,
    /// The image is being sent, or, with everything sent, checked by the
    /// device.
    Running,
    /// The device took the image and restarts with it: it is gone until it
    /// greets the service again.
    Restarting,
    /// The device came back with the new image and runs it on trial: the
    /// service keeps the connection and waits for the device to keep it
    /// (`KEPT`, a little over a minute after it greeted the device again).
    /// Nothing starts meanwhile.
    Confirming,
    /// The device took the image, came back and kept it.
    Done,
    Failed,
}

/// A firmware update, as the controller page follows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = FirmwareUpdate)]
pub struct UpdateStatus {
    pub state: UpdateState,
    /// The device updated.
    #[schema(required = true)]
    pub uid: Option<String>,
    /// Whether that is the device the request is about (`device`), also
    /// while it is not connected.
    pub this_device: bool,
    /// Bytes sent of the image in this attempt, and in all.
    pub sent: u64,
    pub total: u64,
    /// While the image is sent: about how many seconds that still takes, by
    /// how fast it went so far in this attempt; `null` until it can be
    /// told.
    #[schema(required = true)]
    pub sending_left_s: Option<u64>,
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
    /// While confirming: how many seconds are left until the device should
    /// have kept the new firmware.
    #[schema(required = true)]
    pub keep_in_s: Option<u64>,
    /// Why it failed: `update_failed` (the device found the image broken),
    /// `rolled_back` (it came back with the firmware before the image's,
    /// or restarted while it ran the new one on trial, so it went back to
    /// the old one), `not_in_setup`, `too_large`, `not_connected` (it could
    /// not be reached, or did not come back), `device_refused`, `not_kept`
    /// (still on trial well over a minute after it was greeted: the device
    /// does not keep it as it should; a restart now would bring back the
    /// firmware before), `on_trial` (the device refused the update while
    /// the firmware it runs is still on trial), `busy` (the device has a
    /// configuration in force, e.g. of another program).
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
            this_device: false,
            sent: 0,
            total: 0,
            sending_left_s: None,
            attempt: 0,
            firmware_before: None,
            version: None,
            firmware_after: None,
            keep_in_s: None,
            error: None,
            warning: None,
            detail: None,
        }
    }
}

/// How long an image is sent before the time left is told.
const TELL_AFTER: Duration = Duration::from_secs(3);

/// About how many seconds sending the rest of an image takes, with `sent`
/// of `total` bytes sent in `elapsed`; `None` while that says too little.
fn time_left(sent: u64, total: u64, elapsed: Duration) -> Option<u64> {
    if sent == 0 || elapsed < TELL_AFTER {
        return None;
    }
    let left = total.saturating_sub(sent) as f64;
    Some((elapsed.as_secs_f64() * left / sent as f64).ceil() as u64)
}

/// The versions an update is judged by.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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

/// Opens the connection an update runs on: to manage the device over its
/// serial link, opened again after a break (and after the device's
/// restart with the image) within [`UPDATE_TIMING`].
pub type Open = Box<dyn FnOnce() -> Result<osrp::Osrp, osrp::OpenError> + Send>;

/// How long the connection of an update may break, e.g. while the device
/// writes the image and restarts with it, before it is given up.
pub const UPDATE_TIMING: osrp::Timing = osrp::Timing {
    host: osrp::host::HostTiming {
        response: Duration::from_secs(3),
        silence: Duration::from_secs(3),
        ping_every: Duration::from_secs(1),
        chaos_retry: Duration::from_secs(1),
    },
    startup: Duration::from_secs(8),
    resume_within: RECONNECT_WAIT,
    retry_every: Duration::from_millis(250),
};

/// What an update needs.
pub struct UpdateJob {
    /// The link that names the device in requests.
    pub link: String,
    pub image: Vec<u8>,
    /// The version the image itself says.
    pub image_version: Option<String>,
    /// The version the file's name says, used only without one in the
    /// image: never enough to call an update rolled back.
    pub named_version: Option<String>,
    /// Opens the connection the update runs on, once the update counts as
    /// running; lets go of any other connection to the device first.
    pub open: Open,
    /// Runs once the update is over, whatever came of it: e.g. gives the
    /// race its connection to the device back. Not if it never began.
    pub finish: Box<dyn FnOnce() + Send>,
    /// Asked right before each command goes out: in setup.
    pub guard: Guard,
}

impl UpdateJob {
    fn versions(&self) -> Versions {
        Versions {
            image: self.image_version.clone(),
            named: self.named_version.clone(),
        }
    }
}

/// The firmware update of the service: one at a time, in memory only (a
/// restart of the service ends it; the device then keeps or drops the
/// image by its own rules).
#[derive(Clone, Default)]
pub struct FirmwareUpdates {
    status: Arc<Mutex<Followed>>,
    /// Set while one runs, for the race, which starts nothing meanwhile.
    running: Arc<AtomicBool>,
    /// Set by a test to have [`TRIAL_LIMIT`] pass at once.
    #[cfg(test)]
    pub trial_over: Arc<AtomicBool>,
}

/// The last update, with what its status is worked out from.
#[derive(Default)]
struct Followed {
    status: UpdateStatus,
    /// The link that named the device when the update began.
    link: Option<String>,
    /// When the first block of this attempt went out.
    sending_since: Option<Instant>,
}

/// Marks the update over as failed unless it ended otherwise, also when
/// its thread panics.
struct Ending<'a>(&'a FirmwareUpdates);

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        let unfinished = {
            let state = self.0.lock().status.state;
            matches!(
                state,
                UpdateState::Running | UpdateState::Restarting | UpdateState::Confirming
            )
        };
        if unfinished {
            self.0
                .fail("device_refused", Some("the update stopped".into()));
        }
        self.0.running.store(false, Ordering::SeqCst);
    }
}

impl FirmwareUpdates {
    /// Shares the flag that says whether an update runs, e.g. with the
    /// race (`App::firmware_updating`).
    pub fn new(running: Arc<AtomicBool>) -> FirmwareUpdates {
        FirmwareUpdates {
            status: Arc::default(),
            running,
            #[cfg(test)]
            trial_over: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Followed> {
        self.status.lock_or_recover()
    }

    /// How the last update stands; whether it is that of the device asked
    /// about is for the caller to say.
    pub fn status(&self) -> UpdateStatus {
        let followed = self.lock();
        let mut status = followed.status.clone();
        if status.state == UpdateState::Running && status.sent < status.total {
            status.sending_left_s = followed
                .sending_since
                .and_then(|since| time_left(status.sent, status.total, since.elapsed()));
        }
        status
    }

    /// The device of the last update: the link that named it, and its uid.
    pub fn device(&self) -> Option<(String, String)> {
        let followed = self.lock();
        followed.link.clone().zip(followed.status.uid.clone())
    }

    pub fn running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Begins updating the device `before` describes on a thread of its
    /// own; `false` if one runs already. The update opens a connection of
    /// its own with `job.open`, sends the image (beginning again from the
    /// start after a break, up to three times), waits for the device to
    /// come back with it and, while it runs it on trial, keeps the
    /// connection until the device keeps it.
    pub fn start(&self, before: &osrp::Hello, job: UpdateJob) -> bool {
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return false;
        }
        *self.lock() = Followed {
            status: UpdateStatus {
                state: UpdateState::Running,
                uid: Some(before.uid.clone()),
                total: job.image.len() as u64,
                firmware_before: Some(before.firmware.clone()),
                version: job.versions().version().map(str::to_owned),
                ..UpdateStatus::default()
            },
            link: Some(job.link.clone()),
            sending_since: None,
        };
        let updates = self.clone();
        let uid = before.uid.clone();
        let spawned = thread::Builder::new()
            .name("osrp-update".into())
            .spawn(move || {
                let UpdateJob {
                    image,
                    image_version,
                    named_version,
                    open,
                    finish,
                    guard,
                    link: _,
                } = job;
                let versions = Versions {
                    image: image_version,
                    named: named_version,
                };
                {
                    let _ending = Ending(&updates);
                    match open() {
                        Ok(device) => {
                            updates.run(&uid, &device.controller, &image, &versions, &guard);
                            device.controller.close();
                        }
                        Err(error) => {
                            tracing::warn!("OSRP device {uid}: cannot open it to update: {error}");
                            updates.fail("not_connected", Some(error.to_string()));
                        }
                    }
                }
                finish();
            });
        if spawned.is_err() {
            // Nothing runs: no update counts as running.
            drop(Ending(self));
        }
        spawned.is_ok()
    }

    fn run(
        &self,
        uid: &str,
        device: &OsrpController,
        image: &[u8],
        versions: &Versions,
        guard: &Guard,
    ) {
        let hello = device.hello();
        if !hello.uid.eq_ignore_ascii_case(uid) {
            return self.fail(
                "not_connected",
                Some(format!("another device: {}", hello.uid)),
            );
        }
        let before = hello.firmware.clone();
        for attempt in 1..=ATTEMPTS {
            {
                let mut followed = self.lock();
                followed.status.attempt = attempt as u32;
                followed.status.sent = 0;
                followed.sending_since = None;
            }
            let restarts = device.restarts();
            let result = device.update(image, Some(guard.clone()), &mut |step| {
                if let UpdateProgress::Sent { sent, .. } = step {
                    let mut followed = self.lock();
                    followed.status.sent = sent as u64;
                    followed.sending_since.get_or_insert_with(Instant::now);
                }
            });
            match result {
                // Applied, or APPLY went out and its answer was lost: the
                // device restarts, so wait for it rather than begin again.
                Ok(()) | Err(SettingsError::ApplyUnanswered) => {
                    tracing::info!("OSRP device {uid}: firmware image applied; it restarts");
                    return self.after_apply(uid, device, &before, versions, restarts);
                }
                Err(SettingsError::Request(RequestError::Closed | RequestError::NoAnswer))
                    if attempt < ATTEMPTS && device.ended().is_none() =>
                {
                    tracing::warn!("OSRP device {uid}: connection lost during the update; again");
                    wait_until_ready(device);
                }
                Err(e) => {
                    tracing::warn!("OSRP device {uid}: firmware update failed: {e}");
                    let (code, detail) = match &e {
                        SettingsError::Request(RequestError::Refused(code, text)) => {
                            let code = match code.as_str() {
                                "update_failed" | "too_long" => code.as_str(),
                                // UPDATE BEGIN refused while the firmware runs
                                // on trial or a configuration is in force
                                // (section 8).
                                "busy" if device.hello().trial == Some(true) => "on_trial",
                                "busy" => "busy",
                                _ => "device_refused",
                            };
                            (code.to_owned(), text.clone().or(Some(e.to_string())))
                        }
                        SettingsError::Request(RequestError::NotNow) => {
                            ("not_in_setup".to_owned(), None)
                        }
                        SettingsError::Request(_) => ("not_connected".to_owned(), None),
                        SettingsError::TooLarge { .. } => ("too_large".to_owned(), None),
                        _ => ("device_refused".to_owned(), Some(e.to_string())),
                    };
                    return self.fail(&code, detail);
                }
            }
        }
    }

    /// Waits for the device to come back after `APPLY` (a restart beyond
    /// `restarts`) and, while it runs the image on trial, keeps the
    /// connection until it reports `KEPT` (section 8): a valid line a
    /// little over 60 s after `HELLO` keeps it, and the connection sends
    /// `PING` every second. Another restart meanwhile means it fell back:
    /// `rolled_back`. No `KEPT` within [`TRIAL_LIMIT`] of its `HELLO`:
    /// `not_kept`.
    fn after_apply(
        &self,
        uid: &str,
        device: &OsrpController,
        before: &str,
        versions: &Versions,
        restarts: u64,
    ) {
        self.lock().status.state = UpdateState::Restarting;
        let until = Instant::now() + RECONNECT_WAIT;
        while device.restarts() == restarts || !device.is_ready() {
            if device.ended().is_some() || Instant::now() >= until {
                return self.fail("not_connected", None);
            }
            thread::sleep(POLL);
        }
        let hello = device.hello();
        let firmware = hello.firmware.clone();
        tracing::info!("OSRP device {uid}: back with firmware {firmware}");
        self.lock().status.firmware_after = Some(firmware.clone());
        // Back with the old firmware at once: the image did not start.
        if versions
            .image
            .as_ref()
            .is_some_and(|version| *version != firmware && firmware == before)
        {
            return self.fail("rolled_back", None);
        }
        // Kept at once (the device has no trial).
        if hello.trial != Some(true) {
            return self.judge(before, versions, firmware);
        }
        self.lock().status.state = UpdateState::Confirming;
        device.watch_events();
        let restarted = device.restarts();
        let since = Instant::now();
        loop {
            if device.kept() {
                tracing::info!("OSRP device {uid}: kept firmware {firmware}");
                return self.judge(before, versions, firmware);
            }
            if device.restarts() != restarted {
                tracing::warn!("OSRP device {uid}: restarted on trial; the old firmware runs");
                self.lock().status.firmware_after = Some(device.hello().firmware);
                return self.fail("rolled_back", None);
            }
            if device.ended().is_some() {
                return self.fail("not_connected", None);
            }
            let waited = since.elapsed();
            #[cfg(test)]
            let waited = if self.trial_over.load(Ordering::SeqCst) {
                TRIAL_LIMIT
            } else {
                waited
            };
            if waited >= TRIAL_LIMIT {
                tracing::warn!(
                    "OSRP device {uid}: still runs the new firmware on trial after {} s; it \
                     does not keep it as it should",
                    TRIAL_LIMIT.as_secs()
                );
                return self.fail("not_kept", None);
            }
            self.lock().status.keep_in_s = Some(KEEP_AFTER.saturating_sub(waited).as_secs());
            thread::sleep(POLL);
        }
    }

    /// What the firmware the device kept says about the update: with the
    /// image's own version, the firmware before means it did not start
    /// (`rolled_back`) and another one is worth a warning; a version only
    /// from the file's name gives warnings at most, since the name may be
    /// wrong.
    fn judge(&self, before: &str, versions: &Versions, after: String) {
        let status = &mut self.lock().status;
        status.firmware_after = Some(after.clone());
        status.keep_in_s = None;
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

    fn fail(&self, code: &str, detail: Option<String>) {
        let status = &mut self.lock().status;
        status.state = UpdateState::Failed;
        status.keep_in_s = None;
        status.error = Some(code.to_owned());
        status.detail = detail;
    }
}

/// Waits a while for the connection to be set up again after a break.
fn wait_until_ready(device: &OsrpController) {
    let until = Instant::now() + RECONNECT_WAIT;
    while !device.is_ready() && device.ended().is_none() && Instant::now() < until {
        thread::sleep(POLL);
    }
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
                old_osrp: false,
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

    #[test]
    fn the_time_left_is_told_by_how_fast_it_went_so_far() {
        let secs = Duration::from_secs;
        assert_eq!(time_left(0, 1_000, secs(10)), None);
        assert_eq!(time_left(100, 1_000, secs(2)), None, "too early");
        assert_eq!(time_left(100, 1_000, secs(5)), Some(45));
        assert_eq!(time_left(999, 1_000, secs(5)), Some(1));
        assert_eq!(time_left(1_000, 1_000, secs(5)), Some(0));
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
        // The marks of versions 1 and 2 are those of firmwares of an
        // older OSRP: no board, no version, refused as old.
        for version in [1u8, 2] {
            let mut old = vec![0u8; 64];
            old.extend_from_slice(b"\x7fOSC image mark");
            old.push(version);
            for (text, size) in [("pico2w", 16), ("0.3.0", 16)] {
                let mut field = text.as_bytes().to_vec();
                field.resize(size, 0);
                old.extend_from_slice(&field);
            }
            let info = inspect(&old);
            assert!(info.old_osrp, "{version}");
            assert_eq!(info.board, None);
            assert_eq!(info.version, None);
        }
        assert!(!inspect(&pico).old_osrp);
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
