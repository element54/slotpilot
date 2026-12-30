//! Guests signing themselves up by QR code. Race control opens the desk
//! for some hours with a new random key (the link of the QR code carries
//! it, so links of before stop working); guests leave their name, maybe a
//! photo and their car; race control accepts each sign-up (a new driver,
//! and a new car if the guest entered one), merges it with a driver of the
//! same name or rejects it. The guest reads what became of it by a token
//! only their phone knows (stored here as its hash).
//!
//! The photos of a sign-up wait in `<data dir>/photos/signups/`
//! (`<id>.<ext>` the guest's, `<id>.car.<ext>` the car's) until race
//! control decides, so a backup holds them too.
//!
//! The car a driver usually drives (`preferred_car`) is kept with the
//! driver; lane assignment suggests it.

use std::collections::HashMap;
use std::fmt;
use std::io;

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::cars::{CarId, CarInput};
use crate::db::{Database, DbError};
use crate::drivers::{DriverId, DriverInput, DriverName};
use crate::photos::{CarPhotos, PhotoOwner, Photos, is_id};
use crate::record::RecordError;
use crate::roster_file::same_name;

/// The folder of the photos of sign-ups in the photo folder.
pub const SIGNUP_PHOTOS_FOLDER: &str = "signups";

/// How long the desk stays open unless race control says otherwise.
pub const DEFAULT_SIGNUP_HOURS: u32 = 4;

/// The longest the desk stays open at a time: three days.
pub const MAX_SIGNUP_HOURS: u32 = 72;

/// The longest first and last name, maker and model a guest may enter.
pub const MAX_SIGNUP_NAME_CHARS: usize = 40;

/// The longest spoken name a guest may enter.
pub const MAX_SIGNUP_SPOKEN_CHARS: usize = 60;

/// The longest Wi-Fi name (SSIDs have at most 32 bytes) and password (WPA
/// allows 63 characters).
pub const MAX_WIFI_NAME_BYTES: usize = 32;
pub const MAX_WIFI_PASSWORD_CHARS: usize = 63;
/// The shortest Wi-Fi password (WPA needs 8 characters); none at all is
/// an open network.
pub const MIN_WIFI_PASSWORD_CHARS: usize = 8;

/// How long decided sign-ups are kept, so their guest still sees what
/// became of them: a week.
pub const KEEP_DECIDED_S: i64 = 7 * 24 * 60 * 60;

/// A sign-up's id, assigned by the database; never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SignupId(pub i64);

/// A photo of a sign-up: the guest's or their new car's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignupPhoto {
    pub signup: SignupId,
    pub car: bool,
}

impl SignupPhoto {
    pub fn guest(signup: SignupId) -> Self {
        SignupPhoto { signup, car: false }
    }

    pub fn car(signup: SignupId) -> Self {
        SignupPhoto { signup, car: true }
    }
}

impl PhotoOwner for SignupPhoto {
    fn photo_key(&self) -> String {
        if self.car {
            format!("{}.car", self.signup.0)
        } else {
            self.signup.0.to_string()
        }
    }

    fn is_photo_key(key: &str) -> bool {
        is_id(key.strip_suffix(".car").unwrap_or(key))
    }
}

/// The photos of sign-ups in a data folder.
pub type SignupPhotos = Photos<SignupPhoto>;

/// The Wi-Fi guests join to reach the service, shown as a QR code beside
/// the link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct Wifi {
    /// The network's name (SSID): 1 to 32 bytes.
    pub name: String,
    /// WPA's password, 8 to 63 characters; `null` for an open network.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub password: Option<String>,
}

impl Wifi {
    /// The Wi-Fi as it is saved, or why it cannot be.
    pub fn checked(&self) -> Result<Wifi, SignupInvalid> {
        let name = self.name.trim();
        if name.is_empty() || name.len() > MAX_WIFI_NAME_BYTES || has_control(name) {
            return Err(SignupInvalid::Wifi);
        }
        let password = match self.password.as_deref() {
            None | Some("") => None,
            Some(password) => {
                let chars = password.chars().count();
                if !(MIN_WIFI_PASSWORD_CHARS..=MAX_WIFI_PASSWORD_CHARS).contains(&chars)
                    || has_control(password)
                {
                    return Err(SignupInvalid::Wifi);
                }
                Some(password.to_owned())
            }
        };
        Ok(Wifi {
            name: name.to_owned(),
            password,
        })
    }

    /// What a phone reads from a QR code to join the network: `WIFI:` with
    /// the type, name and password, `\`, `;`, `,`, `:` and `"` escaped.
    pub fn qr_text(&self) -> String {
        let escape = |text: &str| {
            let mut escaped = String::with_capacity(text.len());
            for c in text.chars() {
                if matches!(c, '\\' | ';' | ',' | ':' | '"') {
                    escaped.push('\\');
                }
                escaped.push(c);
            }
            escaped
        };
        match &self.password {
            Some(password) => format!(
                "WIFI:T:WPA;S:{};P:{};;",
                escape(&self.name),
                escape(password)
            ),
            None => format!("WIFI:T:nopass;S:{};;", escape(&self.name)),
        }
    }
}

/// The sign-up desk: whether and until when guests may sign up, with which
/// key, and the Wi-Fi they join.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignupDesk {
    /// Until when it is open, in Unix seconds; `None` while closed.
    pub open_until: Option<i64>,
    /// The key the links of this opening carry; `None` while closed.
    pub key: Option<String>,
    /// For how many hours it opens, as last chosen.
    pub hours: u32,
    pub wifi: Option<Wifi>,
}

impl SignupDesk {
    /// Whether guests may sign up at `now` (Unix seconds).
    pub fn is_open(&self, now: i64) -> bool {
        self.key.is_some() && self.open_until.is_some_and(|until| now < until)
    }

    /// The key of the opening, if open at `now`.
    pub fn open_key(&self, now: i64) -> Option<&str> {
        self.key.as_deref().filter(|_| self.is_open(now))
    }
}

/// The car a guest drives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SignupCar {
    /// None of their own, or not said.
    None,
    /// A car already saved, by its id.
    Saved { id: i64 },
    /// A car to create: maker, model or both.
    New {
        #[serde(default)]
        #[cfg_attr(feature = "openapi", schema(required = true))]
        maker: Option<String>,
        #[serde(default)]
        #[cfg_attr(feature = "openapi", schema(required = true))]
        model: Option<String>,
    },
}

/// What a guest enters.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct SignupInput {
    /// 1 to 40 characters.
    pub first_name: String,
    /// Up to 40 characters; empty counts as none.
    #[serde(default)]
    pub last_name: Option<String>,
    /// What announcements call them, if not by the first name: up to 60
    /// characters.
    #[serde(default)]
    pub spoken_name: Option<String>,
    pub car: SignupCar,
}

/// Why what a guest entered was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignupInvalid {
    /// No first name.
    EmptyName,
    /// A text longer than allowed, or with control characters.
    Text,
    /// A new car without maker and model.
    NoCar,
    /// A saved car that does not exist.
    UnknownCar,
    /// A Wi-Fi name or password out of bounds.
    Wifi,
    /// Opening for 0 hours, or more than [`MAX_SIGNUP_HOURS`].
    Hours,
}

impl fmt::Display for SignupInvalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SignupInvalid::EmptyName => "the first name must not be empty",
            SignupInvalid::Text => "a text is too long or holds control characters",
            SignupInvalid::NoCar => "a new car needs a maker or a model",
            SignupInvalid::UnknownCar => "there is no such car",
            SignupInvalid::Wifi => "the Wi-Fi name or password is out of bounds",
            SignupInvalid::Hours => "the desk opens for 1 to 72 hours",
        })
    }
}

/// Why a sign-up could not be saved or decided.
#[derive(Debug)]
pub enum SignupError {
    Invalid(SignupInvalid),
    /// No sign-up with that id.
    NotFound,
    /// Decided already.
    Decided,
    /// The driver to merge with does not exist.
    UnknownDriver,
    Db(DbError),
    Io(io::Error),
}

impl fmt::Display for SignupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SignupError::Invalid(invalid) => write!(f, "{invalid}"),
            SignupError::NotFound => write!(f, "no such sign-up"),
            SignupError::Decided => write!(f, "the sign-up is decided already"),
            SignupError::UnknownDriver => write!(f, "no such driver"),
            SignupError::Db(error) => write!(f, "{error}"),
            SignupError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for SignupError {}

impl From<SignupInvalid> for SignupError {
    fn from(invalid: SignupInvalid) -> Self {
        SignupError::Invalid(invalid)
    }
}

impl From<DbError> for SignupError {
    fn from(error: DbError) -> Self {
        SignupError::Db(error)
    }
}

impl From<rusqlite::Error> for SignupError {
    fn from(error: rusqlite::Error) -> Self {
        SignupError::Db(DbError::Sqlite(error))
    }
}

impl From<RecordError> for SignupError {
    fn from(error: RecordError) -> Self {
        match error {
            RecordError::Db(error) => SignupError::Db(error),
            RecordError::Io(error) => SignupError::Io(error),
            // Checked before; never happens with checked input.
            error => SignupError::Io(io::Error::other(error.to_string())),
        }
    }
}

fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// `text` with single spaces, `None` if empty; refused if longer than
/// `max` characters or with control characters.
fn guest_text(text: Option<&str>, max: usize) -> Result<Option<String>, SignupInvalid> {
    let Some(text) = text else {
        return Ok(None);
    };
    if has_control(text) {
        return Err(SignupInvalid::Text);
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > max {
        return Err(SignupInvalid::Text);
    }
    Ok((!text.is_empty()).then_some(text))
}

impl SignupInput {
    /// The input as it is saved, or the first rule it breaks. Does not
    /// check that a saved car exists.
    pub fn checked(&self) -> Result<SignupInput, SignupInvalid> {
        let first_name = guest_text(Some(&self.first_name), MAX_SIGNUP_NAME_CHARS)?
            .ok_or(SignupInvalid::EmptyName)?;
        let car = match &self.car {
            SignupCar::None => SignupCar::None,
            SignupCar::Saved { id } => SignupCar::Saved { id: *id },
            SignupCar::New { maker, model } => {
                let maker = guest_text(maker.as_deref(), MAX_SIGNUP_NAME_CHARS)?;
                let model = guest_text(model.as_deref(), MAX_SIGNUP_NAME_CHARS)?;
                if maker.is_none() && model.is_none() {
                    return Err(SignupInvalid::NoCar);
                }
                SignupCar::New { maker, model }
            }
        };
        Ok(SignupInput {
            first_name,
            last_name: guest_text(self.last_name.as_deref(), MAX_SIGNUP_NAME_CHARS)?,
            spoken_name: guest_text(self.spoken_name.as_deref(), MAX_SIGNUP_SPOKEN_CHARS)?,
            car,
        })
    }

    pub fn name(&self) -> DriverName {
        DriverName::new(&self.first_name, self.last_name.as_deref())
    }
}

/// What became of a sign-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SignupState {
    /// Waits for race control.
    Pending,
    /// A driver now, new or merged with one there was.
    Accepted,
    Rejected,
}

impl SignupState {
    fn as_str(self) -> &'static str {
        match self {
            SignupState::Pending => "pending",
            SignupState::Accepted => "accepted",
            SignupState::Rejected => "rejected",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "accepted" => SignupState::Accepted,
            "rejected" => SignupState::Rejected,
            _ => SignupState::Pending,
        }
    }
}

/// A saved sign-up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signup {
    pub id: SignupId,
    /// Unix seconds.
    pub created_at: i64,
    pub name: DriverName,
    pub spoken_name: Option<String>,
    /// A saved car that has since been deleted becomes none.
    pub car: SignupCar,
    pub state: SignupState,
    /// The driver it became, once accepted (while that driver exists).
    pub driver: Option<DriverId>,
}

/// How race control decides on a sign-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// A new driver.
    Accept,
    /// The driver there is, keeping their name.
    Merge(DriverId),
    Reject,
}

const COLUMNS: &str = "id, created_at, first_name, last_name, spoken_name, car_id, car_maker, car_model, state, driver_id";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Signup> {
    let car_id: Option<i64> = row.get(5)?;
    let maker: Option<String> = row.get(6)?;
    let model: Option<String> = row.get(7)?;
    let car = match (car_id, maker.is_some() || model.is_some()) {
        (Some(id), _) => SignupCar::Saved { id },
        (None, true) => SignupCar::New { maker, model },
        (None, false) => SignupCar::None,
    };
    Ok(Signup {
        id: SignupId(row.get(0)?),
        created_at: row.get(1)?,
        name: DriverName {
            first: row.get(2)?,
            last: row.get(3)?,
        },
        spoken_name: row.get(4)?,
        car,
        state: SignupState::parse(&row.get::<_, String>(8)?),
        driver: row.get::<_, Option<i64>>(9)?.map(DriverId),
    })
}

/// A short name for a new driver: three letters of the last word, else of
/// the whole name, filled up with `X`.
fn short_name_for(name: &DriverName) -> String {
    let letters = |text: &str| -> Vec<char> {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect()
    };
    let full = name.full();
    let last_word = letters(full.split_whitespace().last().unwrap_or(""));
    let mut source = if last_word.len() >= 3 {
        last_word
    } else {
        letters(&full)
    };
    source.truncate(3);
    while source.len() < 3 {
        source.push('X');
    }
    source.into_iter().collect()
}

/// A new car's name: maker and model.
fn car_name(maker: Option<&str>, model: Option<&str>) -> String {
    [maker, model]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
}

impl Database {
    /// The sign-up desk.
    pub fn signup_desk(&self) -> Result<SignupDesk, DbError> {
        Ok(self.conn().query_row(
            "SELECT open_until, key, hours, wifi_name, wifi_password FROM signup_desk",
            [],
            |row| {
                let wifi_name: Option<String> = row.get(3)?;
                Ok(SignupDesk {
                    open_until: row.get(0)?,
                    key: row.get(1)?,
                    hours: row.get(2)?,
                    wifi: wifi_name.map(|name| Wifi {
                        name,
                        password: row.get(4).ok().flatten(),
                    }),
                })
            },
        )?)
    }

    /// Opens the desk from `now` for `hours` with the new `key`; a desk
    /// open already gets the new key and time.
    pub fn open_signup(&self, key: &str, now: i64, hours: u32) -> Result<SignupDesk, SignupError> {
        if !(1..=MAX_SIGNUP_HOURS).contains(&hours) {
            return Err(SignupInvalid::Hours.into());
        }
        self.conn().execute(
            "UPDATE signup_desk SET open_until = ?1, key = ?2, hours = ?3",
            params![now + i64::from(hours) * 3600, key, hours],
        )?;
        Ok(self.signup_desk()?)
    }

    /// Closes the desk: its key counts no more.
    pub fn close_signup(&self) -> Result<(), DbError> {
        self.conn()
            .execute("UPDATE signup_desk SET open_until = NULL, key = NULL", [])?;
        Ok(())
    }

    /// Sets the Wi-Fi shown beside the link, or none.
    pub fn set_signup_wifi(&self, wifi: Option<&Wifi>) -> Result<(), SignupError> {
        let wifi = wifi.map(Wifi::checked).transpose()?;
        self.conn().execute(
            "UPDATE signup_desk SET wifi_name = ?1, wifi_password = ?2",
            params![
                wifi.as_ref().map(|wifi| &wifi.name),
                wifi.as_ref().and_then(|wifi| wifi.password.as_ref())
            ],
        )?;
        Ok(())
    }

    /// Saves a guest's sign-up, known to them by the token whose hash is
    /// `token_hash`. The photos are saved apart, by its id.
    pub fn create_signup(
        &self,
        input: &SignupInput,
        token_hash: &str,
        now: i64,
    ) -> Result<Signup, SignupError> {
        let input = input.checked()?;
        let (car_id, maker, model) = match &input.car {
            SignupCar::None => (None, None, None),
            SignupCar::Saved { id } => {
                if self.car(CarId(*id))?.is_none() {
                    return Err(SignupInvalid::UnknownCar.into());
                }
                (Some(*id), None, None)
            }
            SignupCar::New { maker, model } => (None, maker.clone(), model.clone()),
        };
        self.conn().execute(
            "INSERT INTO signups (token_hash, created_at, first_name, last_name, spoken_name,
                                  car_id, car_maker, car_model)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                token_hash,
                now,
                input.first_name,
                input.last_name,
                input.spoken_name,
                car_id,
                maker,
                model
            ],
        )?;
        let id = SignupId(self.conn().last_insert_rowid());
        Ok(self.signup(id)?.expect("just saved"))
    }

    pub fn signup(&self, id: SignupId) -> Result<Option<Signup>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM signups WHERE id = ?1"),
                [id.0],
                from_row,
            )
            .optional()?)
    }

    /// The sign-up whose token has the hash `token_hash`.
    pub fn signup_by_token(&self, token_hash: &str) -> Result<Option<Signup>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM signups WHERE token_hash = ?1"),
                [token_hash],
                from_row,
            )
            .optional()?)
    }

    /// Every sign-up kept, oldest first.
    pub fn signups(&self) -> Result<Vec<Signup>, DbError> {
        let mut statement = self
            .conn()
            .prepare(&format!("SELECT {COLUMNS} FROM signups ORDER BY id"))?;
        let signups = statement
            .query_map([], from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(signups)
    }

    /// How many sign-ups wait for race control.
    pub fn pending_signups(&self) -> Result<usize, DbError> {
        let count: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM signups WHERE state = 'pending'",
            [],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// How many sign-ups were made since `since` (Unix seconds).
    pub fn signups_since(&self, since: i64) -> Result<usize, DbError> {
        let count: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM signups WHERE created_at >= ?1",
            [since],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// Forgets sign-ups decided before `before` (Unix seconds).
    pub fn forget_decided_signups(&self, before: i64) -> Result<usize, DbError> {
        Ok(self.conn().execute(
            "DELETE FROM signups WHERE state != 'pending' AND decided_at < ?1",
            [before],
        )?)
    }

    /// Forgets a sign-up whose photos could not be saved.
    pub fn delete_signup(&self, id: SignupId, photos: &SignupPhotos) -> Result<(), SignupError> {
        photos
            .remove(SignupPhoto::guest(id))
            .map_err(SignupError::Io)?;
        photos
            .remove(SignupPhoto::car(id))
            .map_err(SignupError::Io)?;
        self.conn()
            .execute("DELETE FROM signups WHERE id = ?1", [id.0])?;
        Ok(())
    }

    /// Decides on a pending sign-up at `now`. Accepting creates the driver,
    /// marked as a guest, with the guest's photo; merging gives the driver there is the photo
    /// and spoken name only if they have none. Either way a new car is
    /// created with its photo, and the car becomes the driver's preferred
    /// one. The sign-up's photos go. Answers the driver it became.
    pub fn decide_signup(
        &self,
        id: SignupId,
        decision: Decision,
        now: i64,
        signup_photos: &SignupPhotos,
        photos: &Photos,
        car_photos: &CarPhotos,
    ) -> Result<Option<DriverId>, SignupError> {
        let signup = self.signup(id)?.ok_or(SignupError::NotFound)?;
        if signup.state != SignupState::Pending {
            return Err(SignupError::Decided);
        }
        let guest_photo = signup_photos
            .read(SignupPhoto::guest(id))
            .map_err(SignupError::Io)?;
        let car_photo = signup_photos
            .read(SignupPhoto::car(id))
            .map_err(SignupError::Io)?;
        // Photos are written only once the decision is committed: an id
        // of a driver or car rolled back may be given again, and must not
        // come with the guest's photo.
        let mut driver_photo = None;
        let mut new_car_photo = None;
        let driver = self.atomically(|db| -> Result<Option<DriverId>, SignupError> {
            let driver = match decision {
                Decision::Reject => None,
                Decision::Accept => {
                    let driver = db.create_driver(&DriverInput {
                        first_name: signup.name.first.clone(),
                        last_name: signup.name.last.clone(),
                        short_name: short_name_for(&signup.name),
                        spoken_name: signup.spoken_name.clone(),
                        birth_date: None,
                        guest: Some(true),
                    })?;
                    driver_photo = Some((driver.id, guest_photo));
                    Some(driver.id)
                }
                Decision::Merge(driver_id) => {
                    let driver = db.driver(driver_id)?.ok_or(SignupError::UnknownDriver)?;
                    if driver.spoken_name.is_none() && signup.spoken_name.is_some() {
                        db.conn().execute(
                            "UPDATE drivers SET spoken_name = ?2 WHERE id = ?1",
                            params![driver_id.0, signup.spoken_name],
                        )?;
                    }
                    if guest_photo.is_some()
                        && photos.find(driver_id).map_err(SignupError::Io)?.is_none()
                    {
                        driver_photo = Some((driver_id, guest_photo));
                        db.mark_changed(driver_id)?;
                    }
                    Some(driver_id)
                }
            };
            if let Some(driver) = driver {
                let car = match &signup.car {
                    SignupCar::None => None,
                    SignupCar::Saved { id } => Some(CarId(*id)),
                    SignupCar::New { maker, model } => {
                        let car = db.create_car(&CarInput {
                            name: car_name(maker.as_deref(), model.as_deref()),
                            maker: maker.clone(),
                            model: model.clone(),
                            ..CarInput::default()
                        })?;
                        new_car_photo = Some((car.id, car_photo));
                        Some(car.id)
                    }
                };
                if let Some(car) = car {
                    db.set_preferred_car(driver, Some(car))?;
                }
            }
            let state = if driver.is_some() {
                SignupState::Accepted
            } else {
                SignupState::Rejected
            };
            db.conn().execute(
                "UPDATE signups SET state = ?2, driver_id = ?3, decided_at = ?4 WHERE id = ?1",
                params![id.0, state.as_str(), driver.map(|d| d.0), now],
            )?;
            Ok(driver)
        })?;
        // Decided: a photo that cannot be written leaves the driver or car
        // without one, which race control can add again. A new one gets
        // no photo left behind by anything before either.
        let written = |owner: &str, outcome: std::io::Result<()>| {
            if let Err(error) = outcome {
                tracing::error!("cannot write the photo of the {owner} of a sign-up: {error}");
            }
        };
        if let Some((driver, photo)) = driver_photo {
            written(
                "driver",
                match photo {
                    Some(photo) => photos.put(driver, &photo),
                    None => photos.remove(driver),
                },
            );
        }
        if let Some((car, photo)) = new_car_photo {
            written(
                "car",
                match photo {
                    Some(photo) => car_photos.put(car, &photo),
                    None => car_photos.remove(car),
                },
            );
        }
        // The sign-up is decided; photos left behind would only take room.
        let _ = signup_photos.remove(SignupPhoto::guest(id));
        let _ = signup_photos.remove(SignupPhoto::car(id));
        Ok(driver)
    }

    /// The drivers whose name is the sign-up's, ignoring case and extra
    /// spaces, as an import matches them.
    pub fn drivers_named(&self, name: &DriverName) -> Result<Vec<DriverId>, DbError> {
        let full = name.full();
        Ok(self
            .drivers()?
            .into_iter()
            .filter(|driver| same_name(&driver.name.full(), &full))
            .map(|driver| driver.id)
            .collect())
    }

    /// Sets the car a driver usually drives, or none.
    pub fn set_preferred_car(&self, driver: DriverId, car: Option<CarId>) -> Result<(), DbError> {
        self.conn().execute(
            "UPDATE drivers SET preferred_car_id = ?2 WHERE id = ?1",
            params![driver.0, car.map(|car| car.0)],
        )?;
        Ok(())
    }

    /// The car `driver` usually drives, if any.
    pub fn preferred_car(&self, driver: DriverId) -> Result<Option<CarId>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT preferred_car_id FROM drivers WHERE id = ?1",
                [driver.0],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten()
            .map(CarId))
    }

    /// The car each driver usually drives, of those who have one.
    pub fn preferred_cars(&self) -> Result<HashMap<DriverId, CarId>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT id, preferred_car_id FROM drivers WHERE preferred_car_id IS NOT NULL",
        )?;
        let cars = statement
            .query_map([], |row| Ok((DriverId(row.get(0)?), CarId(row.get(1)?))))?
            .collect::<Result<HashMap<_, _>, _>>()?;
        Ok(cars)
    }
}

impl Photos {
    /// The photos of sign-ups, in the folder `signups/` of this one (so a
    /// backup of the photo folder holds them too).
    pub fn signups(&self) -> SignupPhotos {
        Photos::in_folder(self.folder().join(SIGNUP_PHOTOS_FOLDER))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photos::tests::png;

    fn guest(first: &str, last: Option<&str>, car: SignupCar) -> SignupInput {
        SignupInput {
            first_name: first.to_owned(),
            last_name: last.map(str::to_owned),
            spoken_name: None,
            car,
        }
    }

    fn new_car(maker: &str, model: &str) -> SignupCar {
        SignupCar::New {
            maker: Some(maker.to_owned()),
            model: Some(model.to_owned()),
        }
    }

    struct Folders {
        _dir: tempfile::TempDir,
        photos: Photos,
    }

    fn folders() -> Folders {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        Folders { _dir: dir, photos }
    }

    #[test]
    fn a_new_database_has_a_closed_desk_opening_for_four_hours() {
        let db = Database::open_in_memory().unwrap();
        let desk = db.signup_desk().unwrap();
        assert_eq!(desk.hours, DEFAULT_SIGNUP_HOURS);
        assert!(!desk.is_open(0));
        assert_eq!(desk.wifi, None);
    }

    #[test]
    fn the_desk_opens_with_a_key_until_its_time_is_up() {
        let db = Database::open_in_memory().unwrap();
        let desk = db.open_signup("k1", 1000, 2).unwrap();
        assert_eq!(desk.open_until, Some(1000 + 7200));
        assert_eq!(desk.open_key(1000), Some("k1"));
        assert_eq!(desk.open_key(1000 + 7199), Some("k1"));
        assert_eq!(desk.open_key(1000 + 7200), None);
        assert_eq!(db.signup_desk().unwrap().hours, 2);
        let desk = db.open_signup("k2", 2000, 4).unwrap();
        assert_eq!(desk.open_key(2000), Some("k2"));
        db.close_signup().unwrap();
        assert_eq!(db.signup_desk().unwrap().open_key(2000), None);
        assert!(matches!(
            db.open_signup("k", 0, 0),
            Err(SignupError::Invalid(SignupInvalid::Hours))
        ));
        assert!(db.open_signup("k", 0, MAX_SIGNUP_HOURS + 1).is_err());
    }

    #[test]
    fn the_wifi_is_checked_and_kept() {
        let db = Database::open_in_memory().unwrap();
        let wifi = Wifi {
            name: " Club ".to_owned(),
            password: Some("secret12".to_owned()),
        };
        db.set_signup_wifi(Some(&wifi)).unwrap();
        assert_eq!(
            db.signup_desk().unwrap().wifi,
            Some(Wifi {
                name: "Club".to_owned(),
                password: Some("secret12".to_owned())
            })
        );
        let open = Wifi {
            name: "Open".to_owned(),
            password: Some(String::new()),
        };
        db.set_signup_wifi(Some(&open)).unwrap();
        assert_eq!(db.signup_desk().unwrap().wifi.unwrap().password, None);
        let short = Wifi {
            name: "Club".to_owned(),
            password: Some("short".to_owned()),
        };
        assert!(db.set_signup_wifi(Some(&short)).is_err());
        let long = Wifi {
            name: "x".repeat(33),
            password: None,
        };
        assert!(db.set_signup_wifi(Some(&long)).is_err());
        db.set_signup_wifi(None).unwrap();
        assert_eq!(db.signup_desk().unwrap().wifi, None);
    }

    #[test]
    fn the_wifi_qr_text_escapes_its_special_characters() {
        let wifi = Wifi {
            name: r#"My;Net,"1":\"#.to_owned(),
            password: Some("pa;ss:word".to_owned()),
        };
        assert_eq!(
            wifi.qr_text(),
            r#"WIFI:T:WPA;S:My\;Net\,\"1\"\:\\;P:pa\;ss\:word;;"#
        );
        let open = Wifi {
            name: "Open".to_owned(),
            password: None,
        };
        assert_eq!(open.qr_text(), "WIFI:T:nopass;S:Open;;");
    }

    #[test]
    fn guest_input_is_tidied_and_bounded() {
        let input = SignupInput {
            first_name: "  Anna   Lena ".to_owned(),
            last_name: Some(" ".to_owned()),
            spoken_name: Some(" Anna ".to_owned()),
            car: SignupCar::New {
                maker: Some(" ".to_owned()),
                model: Some(" GT3 ".to_owned()),
            },
        };
        let checked = input.checked().unwrap();
        assert_eq!(checked.first_name, "Anna Lena");
        assert_eq!(checked.last_name, None);
        assert_eq!(checked.spoken_name.as_deref(), Some("Anna"));
        assert_eq!(
            checked.car,
            SignupCar::New {
                maker: None,
                model: Some("GT3".to_owned())
            }
        );
        let refused = |input: SignupInput| input.checked().unwrap_err();
        assert_eq!(
            refused(guest(" ", None, SignupCar::None)),
            SignupInvalid::EmptyName
        );
        assert_eq!(
            refused(guest(&"a".repeat(41), None, SignupCar::None)),
            SignupInvalid::Text
        );
        assert_eq!(
            refused(guest("An\u{0}na", None, SignupCar::None)),
            SignupInvalid::Text
        );
        assert_eq!(
            refused(guest(
                "Anna",
                None,
                SignupCar::New {
                    maker: None,
                    model: Some(" ".to_owned())
                }
            )),
            SignupInvalid::NoCar
        );
    }

    #[test]
    fn a_signup_is_found_by_its_token_and_counted() {
        let db = Database::open_in_memory().unwrap();
        let signup = db
            .create_signup(&guest("Anna", Some("Berg"), SignupCar::None), "h1", 100)
            .unwrap();
        assert_eq!(signup.state, SignupState::Pending);
        assert_eq!(signup.name.full(), "Anna Berg");
        assert_eq!(db.signup_by_token("h1").unwrap(), Some(signup.clone()));
        assert_eq!(db.signup_by_token("h2").unwrap(), None);
        assert_eq!(db.pending_signups().unwrap(), 1);
        assert_eq!(db.signups_since(100).unwrap(), 1);
        assert_eq!(db.signups_since(101).unwrap(), 0);
        let unknown_car = guest("Bo", None, SignupCar::Saved { id: 99 });
        assert!(matches!(
            db.create_signup(&unknown_car, "h3", 100),
            Err(SignupError::Invalid(SignupInvalid::UnknownCar))
        ));
    }

    #[test]
    fn a_decision_that_fails_leaves_no_photo_for_the_next_driver() {
        let f = folders();
        let db = Database::open_in_memory().unwrap();
        let signup = db
            .create_signup(&guest("Anna", None, new_car("Maker", "GT")), "h", 100)
            .unwrap();
        let signups = f.photos.signups();
        signups.save(SignupPhoto::guest(signup.id), &png()).unwrap();
        signups.save(SignupPhoto::car(signup.id), &png()).unwrap();
        // The decision fails at its very end.
        db.conn()
            .execute_batch(
                "CREATE TRIGGER refuse BEFORE UPDATE OF state ON signups
                 BEGIN SELECT RAISE(ABORT, 'refused'); END",
            )
            .unwrap();
        let decided = db.decide_signup(
            signup.id,
            Decision::Accept,
            200,
            &signups,
            &f.photos,
            &f.photos.cars(),
        );
        assert!(decided.is_err());
        assert!(db.drivers().unwrap().is_empty());
        // The next driver and car may get the ids again, never the guest's
        // photos.
        let next = db
            .create_driver(&DriverInput::named("Bert", "BER"))
            .unwrap();
        assert_eq!(f.photos.find(next.id).unwrap(), None);
        let car = db
            .create_car(&CarInput {
                name: "Blue".to_owned(),
                ..CarInput::default()
            })
            .unwrap();
        assert_eq!(f.photos.cars().find(car.id).unwrap(), None);
        assert!(
            signups
                .find(SignupPhoto::guest(signup.id))
                .unwrap()
                .is_some(),
            "the sign-up keeps its photo"
        );
    }

    #[test]
    fn accepting_creates_the_driver_and_the_new_car_with_their_photos() {
        let f = folders();
        let db = Database::open_in_memory().unwrap();
        let signup = db
            .create_signup(
                &SignupInput {
                    spoken_name: Some("Anni".to_owned()),
                    ..guest("Anna", Some("Berg"), new_car("Maker", "GT"))
                },
                "h",
                100,
            )
            .unwrap();
        let signups = f.photos.signups();
        signups.save(SignupPhoto::guest(signup.id), &png()).unwrap();
        signups.save(SignupPhoto::car(signup.id), &png()).unwrap();
        let driver = db
            .decide_signup(
                signup.id,
                Decision::Accept,
                200,
                &signups,
                &f.photos,
                &f.photos.cars(),
            )
            .unwrap()
            .unwrap();
        let saved = db.driver(driver).unwrap().unwrap();
        assert_eq!(saved.name.full(), "Anna Berg");
        assert_eq!(saved.short_name, "BER");
        assert_eq!(saved.spoken_name.as_deref(), Some("Anni"));
        assert!(saved.guest);
        assert!(f.photos.find(driver).unwrap().is_some());
        let car = *db.preferred_cars().unwrap().get(&driver).unwrap();
        let car_saved = db.car(car).unwrap().unwrap();
        assert_eq!(car_saved.name, "Maker GT");
        assert!(f.photos.cars().find(car).unwrap().is_some());
        let decided = db.signup(signup.id).unwrap().unwrap();
        assert_eq!(decided.state, SignupState::Accepted);
        assert_eq!(decided.driver, Some(driver));
        assert!(
            signups
                .find(SignupPhoto::guest(signup.id))
                .unwrap()
                .is_none()
        );
        assert_eq!(db.pending_signups().unwrap(), 0);
        assert!(matches!(
            db.decide_signup(
                signup.id,
                Decision::Reject,
                300,
                &signups,
                &f.photos,
                &f.photos.cars()
            ),
            Err(SignupError::Decided)
        ));
    }

    #[test]
    fn merging_keeps_the_driver_and_fills_in_only_what_they_lack() {
        let f = folders();
        let db = Database::open_in_memory().unwrap();
        let anna = db
            .create_driver(&DriverInput::named("anna  berg", "ANB"))
            .unwrap();
        let car = db
            .create_car(&CarInput {
                name: "Blue".to_owned(),
                ..CarInput::default()
            })
            .unwrap();
        let signup = db
            .create_signup(
                &SignupInput {
                    spoken_name: Some("Anni".to_owned()),
                    ..guest("Anna", Some("Berg"), SignupCar::Saved { id: car.id.0 })
                },
                "h",
                100,
            )
            .unwrap();
        assert_eq!(db.drivers_named(&signup.name).unwrap(), vec![anna.id]);
        let signups = f.photos.signups();
        signups.save(SignupPhoto::guest(signup.id), &png()).unwrap();
        let driver = db
            .decide_signup(
                signup.id,
                Decision::Merge(anna.id),
                200,
                &signups,
                &f.photos,
                &f.photos.cars(),
            )
            .unwrap();
        assert_eq!(driver, Some(anna.id));
        let saved = db.driver(anna.id).unwrap().unwrap();
        assert_eq!(saved.name, anna.name);
        assert!(!saved.guest);
        assert_eq!(saved.spoken_name.as_deref(), Some("Anni"));
        assert!(f.photos.find(anna.id).unwrap().is_some());
        assert_eq!(db.drivers().unwrap().len(), 1);
        assert_eq!(db.preferred_cars().unwrap().get(&anna.id), Some(&car.id));
        assert_eq!(db.preferred_car(anna.id).unwrap(), Some(car.id));
        assert_eq!(db.cars().unwrap().len(), 1);
    }

    #[test]
    fn rejecting_creates_nothing_and_old_decisions_are_forgotten() {
        let f = folders();
        let db = Database::open_in_memory().unwrap();
        let signup = db
            .create_signup(&guest("Anna", None, new_car("M", "X")), "h", 100)
            .unwrap();
        let signups = f.photos.signups();
        signups.save(SignupPhoto::car(signup.id), &png()).unwrap();
        let driver = db
            .decide_signup(
                signup.id,
                Decision::Reject,
                200,
                &signups,
                &f.photos,
                &f.photos.cars(),
            )
            .unwrap();
        assert_eq!(driver, None);
        assert!(db.drivers().unwrap().is_empty());
        assert!(db.cars().unwrap().is_empty());
        assert!(signups.find(SignupPhoto::car(signup.id)).unwrap().is_none());
        assert_eq!(
            db.signup(signup.id).unwrap().unwrap().state,
            SignupState::Rejected
        );
        assert_eq!(db.forget_decided_signups(200).unwrap(), 0);
        assert_eq!(db.forget_decided_signups(201).unwrap(), 1);
        assert_eq!(db.signup(signup.id).unwrap(), None);
    }

    #[test]
    fn merging_with_a_driver_who_is_gone_is_refused() {
        let f = folders();
        let db = Database::open_in_memory().unwrap();
        let signup = db
            .create_signup(&guest("Anna", None, SignupCar::None), "h", 100)
            .unwrap();
        assert!(matches!(
            db.decide_signup(
                signup.id,
                Decision::Merge(DriverId(42)),
                200,
                &f.photos.signups(),
                &f.photos,
                &f.photos.cars()
            ),
            Err(SignupError::UnknownDriver)
        ));
        assert_eq!(db.pending_signups().unwrap(), 1);
    }

    #[test]
    fn short_names_come_from_the_last_word_or_are_filled_up() {
        assert_eq!(
            short_name_for(&DriverName::new("Anna", Some("Berg"))),
            "BER"
        );
        assert_eq!(short_name_for(&DriverName::new("Al", None)), "ALX");
        assert_eq!(short_name_for(&DriverName::new("Jo", Some("Li"))), "JOL");
    }

    #[test]
    fn a_deleted_car_leaves_preferences_and_signups() {
        let db = Database::open_in_memory().unwrap();
        let anna = db
            .create_driver(&DriverInput::named("Anna", "ANN"))
            .unwrap();
        let car = db
            .create_car(&CarInput {
                name: "Blue".to_owned(),
                ..CarInput::default()
            })
            .unwrap();
        db.set_preferred_car(anna.id, Some(car.id)).unwrap();
        let signup = db
            .create_signup(
                &guest("Bo", None, SignupCar::Saved { id: car.id.0 }),
                "h",
                1,
            )
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        db.delete_car(car.id, &Photos::new(dir.path()).cars())
            .unwrap();
        assert!(db.preferred_cars().unwrap().is_empty());
        assert_eq!(db.signup(signup.id).unwrap().unwrap().car, SignupCar::None);
    }
}
