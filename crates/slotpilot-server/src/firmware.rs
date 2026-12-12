//! Firmware updates of the OSRP device of the chosen track profile: what an
//! image file says about itself, and the update as a job of its own that
//! the controller page follows.

use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use slotpilot_cc_osrp::auth::Key;
use slotpilot_cc_osrp::device::Guard;
use slotpilot_cc_osrp::{OsrpController, RequestError, SettingsError};
use utoipa::ToSchema;

use crate::connector::Link;

/// The largest image the service takes.
pub const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
/// How often an update is begun again after the connection broke.
const ATTEMPTS: usize = 3;
/// How long to wait for the device to be connected again.
#[cfg(not(test))]
const RECONNECT_WAIT: Duration = Duration::from_secs(90);
#[cfg(test)]
const RECONNECT_WAIT: Duration = Duration::from_secs(5);

/// What an image file says about itself, where it can be read: an ESP-IDF
/// application image names its chip, its version and its project.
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
}

/// A text field of `len` bytes at `at`, cut at its first zero byte.
fn text_at(bytes: &[u8], at: usize, len: usize) -> Option<String> {
    let field = bytes.get(at..at + len)?;
    let end = field.iter().position(|&b| b == 0).unwrap_or(len);
    let text = std::str::from_utf8(&field[..end]).ok()?.trim();
    (!text.is_empty() && text.chars().all(|c| !c.is_control())).then(|| text.to_owned())
}

/// What `bytes` say about themselves.
pub fn inspect(bytes: &[u8]) -> ImageInfo {
    // ESP-IDF: image header (magic 0xE9, chip id at 12), the first
    // segment's header, then the application description (magic
    // 0xABCD5432) with the version at 48 and the project at 80.
    if bytes.first() != Some(&0xE9) || bytes.len() < 112 {
        return ImageInfo::default();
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
    ImageInfo {
        version: described.then(|| text_at(bytes, 48, 32)).flatten(),
        project: described.then(|| text_at(bytes, 80, 32)).flatten(),
        chip,
    }
}

/// Whether an image for `chip` looks made for a device on `board`; `None`
/// if it cannot be told.
pub fn fits_board(chip: Option<&str>, board: &str) -> Option<bool> {
    let simple = |text: &str| {
        text.to_ascii_lowercase()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
    };
    let chip = simple(chip?);
    let board = simple(board);
    if !board.contains("esp32") {
        return Some(false);
    }
    // A board named after its chip family only (`esp32`) fits nothing
    // finer for sure; one naming the variant must name the image's.
    let variant = chip.trim_start_matches("esp32");
    Some(board.contains(&chip) || (variant.is_empty() && board == "esp32"))
}

/// How a firmware update stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpdateState {
    /// None ran since the service started.
    Idle,
    Running,
    /// The device took the image and came back.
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
    /// Bytes sent of the image in this attempt, and in all.
    pub sent: u64,
    pub total: u64,
    /// The attempt under way, from 1; one begins again from the start
    /// after the connection broke.
    pub attempt: u32,
    /// The firmware before, as the device said.
    #[schema(required = true)]
    pub firmware_before: Option<String>,
    /// The version of the image, as given.
    #[schema(required = true)]
    pub version: Option<String>,
    /// The firmware the device reports after its restart.
    #[schema(required = true)]
    pub firmware_after: Option<String>,
    /// Why it failed: `update_failed` (the device found the image broken),
    /// `device_has_key` (it has another key), `not_in_setup`, `too_large`,
    /// `not_connected` (it did not come back), `device_refused`.
    #[schema(required = true)]
    pub error: Option<String>,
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
            detail: None,
        }
    }
}

/// The firmware update of the service: one at a time.
#[derive(Clone, Default)]
pub struct FirmwareUpdates {
    status: Arc<Mutex<UpdateStatus>>,
}

/// What an update needs.
pub struct UpdateJob {
    pub image: Vec<u8>,
    pub version: Option<String>,
    pub key: Key,
    /// Asked right before each command goes out: in setup.
    pub guard: Guard,
}

impl FirmwareUpdates {
    fn lock(&self) -> MutexGuard<'_, UpdateStatus> {
        self.status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn status(&self) -> UpdateStatus {
        self.lock().clone()
    }

    pub fn running(&self) -> bool {
        self.lock().state == UpdateState::Running
    }

    /// Begins updating `device` on a thread of its own; `false` if one runs
    /// already. If the connection breaks, the update begins again from the
    /// start on the device connected anew, up to three times.
    pub fn start(&self, link: Link, device: Arc<OsrpController>, job: UpdateJob) -> bool {
        {
            let mut status = self.lock();
            if status.state == UpdateState::Running {
                return false;
            }
            let hello = device.hello();
            *status = UpdateStatus {
                state: UpdateState::Running,
                uid: Some(hello.uid.clone()),
                total: job.image.len() as u64,
                firmware_before: Some(hello.firmware.clone()),
                version: job.version.clone(),
                ..UpdateStatus::default()
            };
        }
        let updates = self.clone();
        thread::Builder::new()
            .name("osrp-update".into())
            .spawn(move || updates.run(&link, device, &job))
            .is_ok()
    }

    fn run(&self, link: &Link, mut device: Arc<OsrpController>, job: &UpdateJob) {
        let uid = device.hello().uid;
        for attempt in 1..=ATTEMPTS {
            {
                let mut status = self.lock();
                status.attempt = attempt as u32;
                status.sent = 0;
            }
            let boot = device.hello().boot;
            let result = device.update(
                &job.image,
                job.version.as_deref(),
                &job.key,
                Some(job.guard.clone()),
                &mut |sent, _| self.lock().sent = sent as u64,
            );
            match result {
                Ok(()) => {
                    tracing::info!("OSRP device {uid}: firmware image applied; it restarts");
                    // Gone with the restart; the service connects again.
                    drop(device);
                    return match reconnected(link, &uid, Some(&boot)) {
                        Some(device) => {
                            let firmware = device.hello().firmware;
                            tracing::info!("OSRP device {uid}: back with firmware {firmware}");
                            let mut status = self.lock();
                            status.state = UpdateState::Done;
                            status.firmware_after = Some(firmware);
                        }
                        None => self.fail("not_connected", None),
                    };
                }
                Err(SettingsError::Request(RequestError::Closed | RequestError::NoAnswer))
                    if attempt < ATTEMPTS =>
                {
                    tracing::warn!("OSRP device {uid}: connection lost during the update; again");
                    drop(device);
                    match reconnected(link, &uid, None) {
                        Some(again) => device = again,
                        None => return self.fail("not_connected", None),
                    }
                }
                Err(e) => {
                    tracing::warn!("OSRP device {uid}: firmware update failed: {e}");
                    let (code, detail) = match &e {
                        SettingsError::Request(RequestError::Refused(code, text)) => {
                            let code = match code.as_str() {
                                "update_failed" | "too_long" | "busy" => code.as_str(),
                                _ => "device_refused",
                            };
                            (code.to_owned(), text.clone().or(Some(e.to_string())))
                        }
                        SettingsError::Request(RequestError::NotNow) => {
                            ("not_in_setup".to_owned(), None)
                        }
                        SettingsError::Request(_) => ("not_connected".to_owned(), None),
                        SettingsError::DeviceHasKey => ("device_has_key".to_owned(), None),
                        SettingsError::TooLarge { .. } => ("too_large".to_owned(), None),
                        _ => ("device_refused".to_owned(), Some(e.to_string())),
                    };
                    return self.fail(&code, detail);
                }
            }
        }
    }

    fn fail(&self, code: &str, detail: Option<String>) {
        let mut status = self.lock();
        status.state = UpdateState::Failed;
        status.error = Some(code.to_owned());
        status.detail = detail;
    }
}

/// The device `uid` once connected again, with another `boot` than
/// `before` if given; `None` if it does not come back in time.
fn reconnected(link: &Link, uid: &str, before: Option<&str>) -> Option<Arc<OsrpController>> {
    let until = Instant::now() + RECONNECT_WAIT;
    while Instant::now() < until {
        if let Some(device) = link.osrp() {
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
mod tests {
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
    fn the_chip_is_held_against_the_board() {
        assert_eq!(fits_board(Some("esp32s3"), "esp32-s3"), Some(true));
        assert_eq!(fits_board(Some("esp32c3"), "esp32-s3"), Some(false));
        assert_eq!(fits_board(Some("esp32s3"), "rp2350"), Some(false));
        assert_eq!(fits_board(None, "esp32-s3"), None);
    }
}
