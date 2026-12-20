//! Local users and logins: password hashes, session tokens, API tokens for
//! programs, the login throttle, and the user and token operations with
//! their permission checks.
//!
//! A request's credential is a session token (from the login cookie) or an
//! API token (from an `Authorization: Bearer` header); both are passed on as
//! the same `Option<&str>`, told apart by their form (`sp_` begins an API
//! token), and give the caller a role ([`Caller`]).

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use sha2::{Digest, Sha256};
use slotpilot_core::LockExt;
use slotpilot_store::{
    ApiToken, CommandGiver, Database, DbError, NewApiToken, Role, User, UserError,
};

use crate::bytes::{hex, random_bytes};

/// The shortest password accepted.
pub const MIN_PASSWORD_CHARS: usize = 8;
/// Longer input is refused before hashing, so it cannot tie up the CPU.
const MAX_PASSWORD_BYTES: usize = 1024;
pub(crate) const MAX_NAME_CHARS: usize = 40;

/// Hashes a password with Argon2id and a random salt from the OS.
pub fn hash_password(password: &str) -> String {
    Argon2::default()
        .hash_password(password.as_bytes())
        .expect("the OS random number generator works")
        .to_string()
}

/// Whether `password` matches a hash from [`hash_password`].
pub fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|hash| {
        Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    })
}

/// A hash to check passwords of unknown users against, so that a login
/// takes as long whether the name exists or not.
fn dummy_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| hash_password("no user has this password"))
}

/// A new session token: 256 random bits from the OS, as hex.
pub fn new_token() -> String {
    hex(&random_bytes::<32>())
}

/// Whether `text` looks like a token from [`new_token`].
pub fn is_token(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What begins every API token.
pub const API_TOKEN_PREFIX: &str = "sp_";

/// A new API token's secret: [`API_TOKEN_PREFIX`] and 256 random bits from
/// the OS, as hex.
pub fn new_api_token() -> String {
    format!("{API_TOKEN_PREFIX}{}", new_token())
}

/// Whether `text` looks like an API token from [`new_api_token`].
pub fn is_api_token(text: &str) -> bool {
    text.strip_prefix(API_TOKEN_PREFIX).is_some_and(is_token)
}

/// What the database stores of a token (a session's or an API token's):
/// its SHA-256 hash.
pub fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// A random password of 16 letters and digits, leaving out ones that are
/// easy to mix up.
pub fn random_password() -> String {
    const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut password = String::new();
    while password.len() < 16 {
        for byte in random_bytes::<32>() {
            // Skip the top values that would favour the first letters.
            let limit = 256 - 256 % ALPHABET.len();
            if usize::from(byte) < limit && password.len() < 16 {
                password.push(char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]));
            }
        }
    }
    password
}

/// A user name without surrounding spaces, if it is acceptable.
fn clean_name(name: &str) -> Result<&str, AuthError> {
    let name = name.trim();
    let length = name.chars().count();
    if length == 0 || length > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(AuthError::InvalidName);
    }
    Ok(name)
}

fn check_new_password(password: &str) -> Result<(), AuthError> {
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(AuthError::PasswordTooLong);
    }
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(AuthError::PasswordTooShort);
    }
    Ok(())
}

/// Slows down guessing: after a few failed logins from one address, each
/// further attempt has to wait, twice as long each time. An IPv6 client
/// counts by its /64 network, which one machine can take all addresses of.
#[derive(Default)]
pub struct LoginThrottle {
    /// By `throttle_key`; at most `MAX_CLIENTS`.
    attempts: HashMap<IpAddr, Attempts>,
}

struct Attempts {
    /// Attempts since the last success; each counts as failed until it
    /// succeeds, so parallel attempts cannot slip through.
    count: u32,
    last: Instant,
}

/// Attempts that never have to wait.
const FREE_ATTEMPTS: u32 = 3;
const MAX_WAIT: Duration = Duration::from_secs(60);
/// After this long without an attempt, an address starts afresh.
const FORGET_AFTER: Duration = Duration::from_secs(15 * 60);
/// How many clients the throttle keeps; beyond it the one longest quiet
/// is forgotten first.
const MAX_CLIENTS: usize = 4096;

/// What the throttle counts a client by: an IPv4 address (also in IPv6
/// form), or the /64 network of an IPv6 address.
fn throttle_key(client: IpAddr) -> IpAddr {
    match client {
        IpAddr::V4(_) => client,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(Ipv6Addr::from(u128::from(v6) & !u128::from(u64::MAX))),
        },
    }
}

impl LoginThrottle {
    /// Records an attempt from `client`, or says how long it has to wait.
    pub fn attempt(&mut self, client: IpAddr, now: Instant) -> Result<(), Duration> {
        self.attempts
            .retain(|_, a| now.saturating_duration_since(a.last) < FORGET_AFTER);
        let client = throttle_key(client);
        if self.attempts.len() >= MAX_CLIENTS && !self.attempts.contains_key(&client) {
            let quietest = self
                .attempts
                .iter()
                .min_by_key(|(_, attempts)| attempts.last)
                .map(|(key, _)| *key);
            if let Some(quietest) = quietest {
                self.attempts.remove(&quietest);
            }
        }
        let attempts = self.attempts.entry(client).or_insert(Attempts {
            count: 0,
            last: now,
        });
        if attempts.count >= FREE_ATTEMPTS {
            let exponent = (attempts.count - FREE_ATTEMPTS).min(6);
            let wait = Duration::from_secs(1 << exponent).min(MAX_WAIT);
            let waited = now.saturating_duration_since(attempts.last);
            if waited < wait {
                return Err(wait - waited);
            }
        }
        attempts.count += 1;
        attempts.last = now;
        Ok(())
    }

    /// The attempt worked: `client` starts afresh.
    pub fn succeeded(&mut self, client: IpAddr) {
        self.attempts.remove(&throttle_key(client));
    }
}

#[derive(Debug)]
pub enum AuthError {
    Db(DbError),
    /// No valid login.
    Unauthorized,
    /// Logged in, but the role may not do this.
    Forbidden,
    /// The first administrator exists already.
    SetupDone,
    WrongCredentials,
    TooManyAttempts(Duration),
    InvalidName,
    PasswordTooShort,
    PasswordTooLong,
    NameTaken,
    UnknownUser,
    LastAdmin,
    /// Administrators cannot delete their own account.
    OwnAccount,
    /// A login must last from [`MIN_SESSION_LIFETIME`] to
    /// [`MAX_SESSION_LIFETIME`], in whole hours.
    InvalidLifetime,
    /// Only a user's login may do this, not an API token.
    LoginOnly,
    /// An API token expires after 1 to [`MAX_TOKEN_DAYS`] days, or never.
    InvalidExpiry,
    UnknownToken,
}

/// The longest an API token may be made to last: 10 years.
pub const MAX_TOKEN_DAYS: u32 = 3650;

/// How often the time an API token was last used is written at most.
const TOUCH_EVERY_S: i64 = 60;

/// The shortest a login may be set to last: 1 hour.
pub const MIN_SESSION_LIFETIME: Duration = Duration::from_secs(60 * 60);
/// The longest a login may be set to last: 30 days.
pub const MAX_SESSION_LIFETIME: Duration = Duration::from_secs(30 * 24 * 60 * 60);

impl From<DbError> for AuthError {
    fn from(error: DbError) -> Self {
        AuthError::Db(error)
    }
}

impl From<UserError> for AuthError {
    fn from(error: UserError) -> Self {
        match error {
            UserError::Db(error) => AuthError::Db(error),
            UserError::SetupDone => AuthError::SetupDone,
            UserError::NameTaken => AuthError::NameTaken,
            UserError::UnknownUser => AuthError::UnknownUser,
            UserError::LastAdmin => AuthError::LastAdmin,
        }
    }
}

/// Where a browser stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// No user exists yet: the first administrator has to be created.
    Setup,
    /// Nobody is logged in; `open`: race control is open to everyone
    /// without a login, who then has its rights.
    LoggedOut {
        open: bool,
    },
    LoggedIn(User),
    /// A program with an API token.
    Token(ApiToken),
}

/// Who sent a request with a valid credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    /// A user, logged in with the session cookie.
    User(User),
    /// A program, with an API token.
    Token(ApiToken),
    /// Anyone without a login while race control is open to everyone
    /// (the setting `open_race_control`): race control's rights, no name.
    Anyone,
}

impl Caller {
    /// The role the caller has.
    pub fn role(&self) -> Role {
        match self {
            Caller::User(user) => user.role,
            Caller::Token(token) => token.role,
            Caller::Anyone => Role::RaceControl,
        }
    }

    /// The name the logs keep for what the caller does; none without a
    /// login, which the logs show as such.
    pub fn giver(&self) -> Option<CommandGiver> {
        let (name, token) = match self {
            Caller::User(user) => (&user.name, false),
            Caller::Token(token) => (&token.name, true),
            Caller::Anyone => return None,
        };
        Some(CommandGiver {
            name: name.clone(),
            token,
        })
    }

    /// The user, unless an API token sent the request or nobody logged in.
    pub fn user(&self) -> Option<&User> {
        match self {
            Caller::User(user) => Some(user),
            Caller::Token(_) | Caller::Anyone => None,
        }
    }
}

/// A new API token with its secret, which is never shown again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewToken {
    pub token: ApiToken,
    pub secret: String,
}

/// A new session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub user: User,
    pub token: String,
    pub lifetime: Duration,
}

type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Users and logins, shared by all requests.
#[derive(Clone)]
pub struct Auth {
    db: Arc<Mutex<Database>>,
    throttle: Arc<Mutex<LoginThrottle>>,
    /// Unix seconds; replaced in tests.
    clock: Clock,
}

/// The host clock in whole Unix seconds.
pub(crate) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

impl Auth {
    /// Auth on a database of its own, for tests.
    #[cfg(test)]
    pub fn new(db: Database) -> Self {
        Self::shared(Arc::new(Mutex::new(db)))
    }

    /// Auth on a database that other parts of the service use too.
    pub fn shared(db: Arc<Mutex<Database>>) -> Self {
        Self {
            db,
            throttle: Arc::default(),
            clock: Arc::new(unix_now),
        }
    }

    #[cfg(test)]
    fn with_clock(db: Database, clock: Clock) -> Self {
        Self {
            db: Arc::new(Mutex::new(db)),
            throttle: Arc::default(),
            clock,
        }
    }

    fn db(&self) -> MutexGuard<'_, Database> {
        self.db.lock_or_recover()
    }

    /// The time now, in Unix seconds.
    pub fn now(&self) -> i64 {
        (self.clock)()
    }

    /// Who a credential belongs to, if it is valid now: the user of a
    /// session token, or an API token that was not revoked and has not
    /// expired. Using an API token is noted, at most once a minute.
    pub fn caller(&self, token: Option<&str>) -> Result<Option<Caller>, AuthError> {
        let Some(token) = token else {
            return Ok(None);
        };
        let now = (self.clock)();
        if is_api_token(token) {
            let mut db = self.db();
            let Some(mut found) = db.api_token_by_hash(&token_hash(token), now)? else {
                return Ok(None);
            };
            if found
                .last_used_at
                .is_none_or(|last| now.saturating_sub(last) >= TOUCH_EVERY_S)
            {
                db.touch_api_token(found.id, now)?;
                found.last_used_at = Some(now);
            }
            return Ok(Some(Caller::Token(found)));
        }
        if !is_token(token) {
            return Ok(None);
        }
        Ok(self
            .db()
            .session_user(&token_hash(token), now)?
            .map(Caller::User))
    }

    /// Who a credential belongs to, as [`Auth::caller`]; without a valid
    /// one [`Caller::Anyone`] while race control is open to everyone.
    pub fn caller_or_anyone(&self, token: Option<&str>) -> Result<Option<Caller>, AuthError> {
        if let Some(caller) = self.caller(token)? {
            return Ok(Some(caller));
        }
        Ok(self.db().open_race_control()?.then_some(Caller::Anyone))
    }

    /// Who a credential belongs to, or [`AuthError::Unauthorized`]; without
    /// one [`Caller::Anyone`] while race control is open to everyone.
    pub fn require(&self, token: Option<&str>) -> Result<Caller, AuthError> {
        self.caller_or_anyone(token)?.ok_or(AuthError::Unauthorized)
    }

    /// Who a credential belongs to, if their role is at least `role`:
    /// [`AuthError::Unauthorized`] without a valid one (also while race
    /// control is open to everyone, for what needs more than its rights),
    /// [`AuthError::Forbidden`] with a lesser role.
    pub fn require_role(&self, token: Option<&str>, role: Role) -> Result<Caller, AuthError> {
        let caller = self.require(token)?;
        if caller.role() < role {
            return Err(match caller {
                Caller::Anyone => AuthError::Unauthorized,
                _ => AuthError::Forbidden,
            });
        }
        Ok(caller)
    }

    fn require_admin(&self, token: Option<&str>) -> Result<Caller, AuthError> {
        self.require_role(token, Role::Admin)
    }

    /// An administrator logged in as a user, not with an API token.
    fn require_admin_login(&self, token: Option<&str>) -> Result<User, AuthError> {
        match self.require_admin(token)? {
            Caller::User(user) => Ok(user),
            Caller::Token(_) => Err(AuthError::LoginOnly),
            Caller::Anyone => Err(AuthError::Unauthorized),
        }
    }

    pub fn status(&self, token: Option<&str>) -> Result<Status, AuthError> {
        match self.caller(token)? {
            Some(Caller::User(user)) => return Ok(Status::LoggedIn(user)),
            Some(Caller::Token(token)) => return Ok(Status::Token(token)),
            Some(Caller::Anyone) | None => {}
        }
        let db = self.db();
        Ok(if db.has_users()? {
            Status::LoggedOut {
                open: db.open_race_control()?,
            }
        } else {
            Status::Setup
        })
    }

    /// Creates the first administrator and logs them in. Refused once any
    /// user exists.
    pub fn setup(&self, name: &str, password: &str) -> Result<Login, AuthError> {
        let name = clean_name(name)?;
        check_new_password(password)?;
        if self.db().has_users()? {
            return Err(AuthError::SetupDone);
        }
        let hash = hash_password(password);
        // The database checks again, in one transaction with the insert.
        let user = self.db().create_first_admin(name, &hash)?;
        self.start_session(user)
    }

    pub fn login(&self, name: &str, password: &str, client: IpAddr) -> Result<Login, AuthError> {
        self.throttle
            .lock_or_recover()
            .attempt(client, Instant::now())
            .map_err(AuthError::TooManyAttempts)?;
        let user = self.db().user_by_name(name.trim())?;
        let hash = match &user {
            Some(user) => self.db().password_hash(user.id)?,
            None => None,
        };
        // Hash outside the database lock: it takes a while.
        let matches = verify_password(password, hash.as_deref().unwrap_or(dummy_hash()));
        match user {
            Some(user) if matches && hash.is_some() => {
                self.throttle.lock_or_recover().succeeded(client);
                self.start_session(user)
            }
            _ => Err(AuthError::WrongCredentials),
        }
    }

    /// The log line for a refused login. It names only a user that exists,
    /// as stored: whatever else was typed into the name field (a password,
    /// line breaks that forge log lines) stays out of the log.
    pub fn refused_login(&self, name: &str, client: IpAddr, error: &AuthError) -> String {
        let known = self.db().user_by_name(name.trim()).ok().flatten();
        let who = known.map_or_else(|| "an unknown user".to_owned(), |user| user.name);
        format!("login of {who} from {client} refused: {error:?}")
    }

    fn start_session(&self, user: User) -> Result<Login, AuthError> {
        let token = new_token();
        let mut db = self.db();
        let lifetime = db.session_lifetime()?;
        let now = (self.clock)();
        let expires_at = now.saturating_add(i64::try_from(lifetime.as_secs()).unwrap_or(i64::MAX));
        db.create_session(&token_hash(&token), user.id, expires_at, now)?;
        Ok(Login {
            user,
            token,
            lifetime,
        })
    }

    /// Ends the session of `token`, if there is one. An API token stays: it
    /// is revoked on its own.
    pub fn logout(&self, token: Option<&str>) -> Result<(), AuthError> {
        if let Some(token) = token.filter(|token| is_token(token)) {
            self.db().delete_session(&token_hash(token))?;
        }
        Ok(())
    }

    /// Changes the logged-in user's own password after checking the current
    /// one. Their other sessions end. An API token has no password.
    pub fn change_password(
        &self,
        token: Option<&str>,
        current: &str,
        new: &str,
        client: IpAddr,
    ) -> Result<(), AuthError> {
        let user = match self.require(token)? {
            Caller::User(user) => user,
            Caller::Token(_) => return Err(AuthError::LoginOnly),
            Caller::Anyone => return Err(AuthError::Unauthorized),
        };
        check_new_password(new)?;
        self.throttle
            .lock_or_recover()
            .attempt(client, Instant::now())
            .map_err(AuthError::TooManyAttempts)?;
        let hash = self
            .db()
            .password_hash(user.id)?
            .ok_or(AuthError::UnknownUser)?;
        if !verify_password(current, &hash) {
            return Err(AuthError::WrongCredentials);
        }
        self.throttle.lock_or_recover().succeeded(client);
        let hash = hash_password(new);
        let mut db = self.db();
        db.set_password_hash(user.id, &hash)?;
        db.delete_sessions_of(user.id, token.map(token_hash).as_deref())?;
        Ok(())
    }

    /// Every user. Administrators only.
    pub fn users(&self, token: Option<&str>) -> Result<Vec<User>, AuthError> {
        self.require_admin(token)?;
        Ok(self.db().users()?)
    }

    /// Creates a user. Administrators only.
    pub fn create_user(
        &self,
        token: Option<&str>,
        name: &str,
        password: &str,
        role: Role,
    ) -> Result<User, AuthError> {
        self.require_admin(token)?;
        let name = clean_name(name)?;
        check_new_password(password)?;
        let hash = hash_password(password);
        Ok(self.db().create_user(name, role, &hash)?)
    }

    /// Deletes a user and their sessions. Administrators only; they cannot
    /// delete themselves, and the last administrator stays.
    pub fn delete_user(&self, token: Option<&str>, id: i64) -> Result<(), AuthError> {
        let admin = self.require_admin(token)?;
        if admin.user().is_some_and(|admin| admin.id == id) {
            return Err(AuthError::OwnAccount);
        }
        Ok(self.db().delete_user(id)?)
    }

    /// Sets another user's password, without knowing the old one, and ends
    /// that user's sessions (except the caller's own). Administrators only.
    pub fn set_password(
        &self,
        token: Option<&str>,
        id: i64,
        password: &str,
    ) -> Result<(), AuthError> {
        let admin = self.require_admin(token)?;
        check_new_password(password)?;
        let hash = hash_password(password);
        let mut db = self.db();
        db.set_password_hash(id, &hash)?;
        let own = admin.user().is_some_and(|admin| admin.id == id);
        let keep = own.then(|| token.map(token_hash)).flatten();
        db.delete_sessions_of(id, keep.as_deref())?;
        Ok(())
    }

    /// How long a new login lasts. Administrators only.
    pub fn session_lifetime(&self, token: Option<&str>) -> Result<Duration, AuthError> {
        self.require_admin(token)?;
        Ok(self.db().session_lifetime()?)
    }

    /// Sets how long new logins last, in whole hours within the allowed
    /// range; logins that exist keep their end. Administrators only.
    pub fn set_session_lifetime(
        &self,
        token: Option<&str>,
        lifetime: Duration,
    ) -> Result<(), AuthError> {
        self.require_admin(token)?;
        let whole_hours =
            lifetime.as_secs().is_multiple_of(60 * 60) && lifetime.subsec_nanos() == 0;
        if !whole_hours || !(MIN_SESSION_LIFETIME..=MAX_SESSION_LIFETIME).contains(&lifetime) {
            return Err(AuthError::InvalidLifetime);
        }
        Ok(self.db().set_session_lifetime(lifetime)?)
    }

    /// Whether race control is open to everyone without a login.
    /// Administrators only.
    pub fn open_race_control(&self, token: Option<&str>) -> Result<bool, AuthError> {
        self.require_admin(token)?;
        Ok(self.db().open_race_control()?)
    }

    /// Opens race control to everyone without a login, or closes it.
    /// Administrators only.
    pub fn set_open_race_control(&self, token: Option<&str>, open: bool) -> Result<(), AuthError> {
        self.require_admin(token)?;
        Ok(self.db().set_open_race_control(open)?)
    }

    /// Changes a user's role. Administrators only; the last administrator
    /// stays one.
    pub fn set_role(&self, token: Option<&str>, id: i64, role: Role) -> Result<User, AuthError> {
        self.require_admin(token)?;
        Ok(self.db().set_role(id, role)?)
    }

    /// The web addresses whose pages may call every endpoint with an API
    /// token. Administrators logged in as a user only, so that a token
    /// cannot widen where it may be used.
    pub fn cors_origins(&self, token: Option<&str>) -> Result<Vec<String>, AuthError> {
        self.require_admin_login(token)?;
        Ok(self.db().cors_origins()?)
    }

    /// Replaces the web addresses of [`Auth::cors_origins`], as given
    /// (the server checks and normalises them first).
    pub fn set_cors_origins(
        &self,
        token: Option<&str>,
        origins: &[String],
    ) -> Result<(), AuthError> {
        self.require_admin_login(token)?;
        Ok(self.db().set_cors_origins(origins)?)
    }

    /// Whether pages from `origin` (normalised) may call every endpoint;
    /// a database error counts as no.
    pub fn allows_origin(&self, origin: &str) -> bool {
        match self.db().cors_origins() {
            Ok(origins) => origins.iter().any(|allowed| allowed == origin),
            Err(error) => {
                tracing::error!("cannot read the allowed web addresses: {error}");
                false
            }
        }
    }

    /// Every API token, without secrets. Administrators logged in as a
    /// user only.
    pub fn tokens(&self, token: Option<&str>) -> Result<Vec<ApiToken>, AuthError> {
        self.require_admin_login(token)?;
        Ok(self.db().api_tokens()?)
    }

    /// Makes an API token with `role`, lasting `expires_in_days` or for
    /// good. The secret is in the answer and nowhere else. Administrators
    /// logged in as a user only, so that a token cannot make others.
    pub fn create_token(
        &self,
        token: Option<&str>,
        name: &str,
        role: Role,
        expires_in_days: Option<u32>,
    ) -> Result<NewToken, AuthError> {
        let admin = self.require_admin_login(token)?;
        let name = clean_name(name)?;
        if expires_in_days.is_some_and(|days| !(1..=MAX_TOKEN_DAYS).contains(&days)) {
            return Err(AuthError::InvalidExpiry);
        }
        let now = (self.clock)();
        let secret = new_api_token();
        let token = self.db().create_api_token(&NewApiToken {
            name,
            role,
            secret_hash: &token_hash(&secret),
            created_at: now,
            created_by: &admin.name,
            expires_at: expires_in_days.map(|days| now + i64::from(days) * 24 * 60 * 60),
        })?;
        Ok(NewToken { token, secret })
    }

    /// Revokes an API token: it no longer counts, from the next request
    /// on. Administrators logged in as a user only.
    pub fn revoke_token(&self, token: Option<&str>, id: i64) -> Result<(), AuthError> {
        self.require_admin_login(token)?;
        if !self.db().delete_api_token(id)? {
            return Err(AuthError::UnknownToken);
        }
        Ok(())
    }
}

/// Gives a user a new random password from the command line, and ends all
/// their sessions. Returns the user and the new password.
pub fn reset_password(db: &mut Database, name: &str) -> Result<(User, String), AuthError> {
    let user = db
        .user_by_name(name.trim())?
        .ok_or(AuthError::UnknownUser)?;
    let password = random_password();
    db.set_password_hash(user.id, &hash_password(&password))?;
    db.delete_sessions_of(user.id, None)?;
    Ok((user, password))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI64, Ordering};

    use super::*;

    const CLIENT: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
    const OTHER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 2));

    /// Auth on an empty database, with a clock the test can move.
    fn auth() -> (Auth, Arc<AtomicI64>) {
        let now = Arc::new(AtomicI64::new(1_000));
        let clock = now.clone();
        let auth = Auth::with_clock(
            Database::open_in_memory().unwrap(),
            Arc::new(move || clock.load(Ordering::SeqCst)),
        );
        (auth, now)
    }

    /// Auth with an administrator `Anna` (password `anna-password`),
    /// logged in.
    fn with_admin() -> (Auth, Arc<AtomicI64>, String) {
        let (auth, now) = auth();
        let login = auth.setup("Anna", "anna-password").unwrap();
        (auth, now, login.token)
    }

    #[test]
    fn passwords_are_hashed_with_argon2_and_a_random_salt() {
        let hash = hash_password("secret-1");
        assert!(hash.starts_with("$argon2id$"));
        assert_ne!(hash, hash_password("secret-1"));
        assert!(verify_password("secret-1", &hash));
        assert!(!verify_password("secret-2", &hash));
        assert!(!verify_password("secret-1", "not a hash"));
    }

    #[test]
    fn tokens_are_random_hex_and_stored_hashed() {
        let token = new_token();
        assert!(is_token(&token));
        assert_ne!(token, new_token());
        assert!(!is_token("abc"));
        assert!(!is_token(&"z".repeat(64)));
        assert_eq!(token_hash(&token), token_hash(&token));
        assert_ne!(token_hash(&token), token);
        assert_eq!(token_hash(&token).len(), 64);
    }

    #[test]
    fn random_passwords_are_long_and_differ() {
        let password = random_password();
        assert_eq!(password.len(), 16);
        assert!(password.chars().all(|c| c.is_ascii_alphanumeric()));
        assert!(!password.contains(['0', 'O', '1', 'l', 'I']));
        assert_ne!(password, random_password());
    }

    #[test]
    fn the_throttle_lets_a_few_attempts_through_then_doubles_the_wait() {
        let mut throttle = LoginThrottle::default();
        let start = Instant::now();
        for _ in 0..FREE_ATTEMPTS {
            assert_eq!(throttle.attempt(CLIENT, start), Ok(()));
        }
        assert_eq!(throttle.attempt(CLIENT, start), Err(Duration::from_secs(1)));
        assert_eq!(throttle.attempt(OTHER, start), Ok(()));
        let later = start + Duration::from_secs(1);
        assert_eq!(throttle.attempt(CLIENT, later), Ok(()));
        assert_eq!(
            throttle.attempt(CLIENT, later + Duration::from_millis(500)),
            Err(Duration::from_millis(1_500))
        );
    }

    #[test]
    fn the_throttle_waits_at_most_a_minute() {
        let mut throttle = LoginThrottle::default();
        let mut now = Instant::now();
        for _ in 0..20 {
            while throttle.attempt(CLIENT, now).is_err() {
                now += Duration::from_secs(1);
            }
        }
        assert_eq!(throttle.attempt(CLIENT, now), Err(MAX_WAIT));
    }

    #[test]
    fn the_throttle_forgets_after_success_or_a_quiet_while() {
        let mut throttle = LoginThrottle::default();
        let start = Instant::now();
        for _ in 0..FREE_ATTEMPTS {
            throttle.attempt(CLIENT, start).unwrap();
        }
        throttle.succeeded(CLIENT);
        assert_eq!(throttle.attempt(CLIENT, start), Ok(()));

        for _ in 0..FREE_ATTEMPTS {
            let _ = throttle.attempt(OTHER, start);
        }
        assert!(throttle.attempt(OTHER, start).is_err());
        assert_eq!(throttle.attempt(OTHER, start + FORGET_AFTER), Ok(()));
    }

    #[test]
    fn the_throttle_counts_an_ipv6_network_as_one_client() {
        let mut throttle = LoginThrottle::default();
        let start = Instant::now();
        let address = |last: u16| IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 1, 2, 0, 0, 0, last));
        for last in 0..FREE_ATTEMPTS {
            throttle.attempt(address(last as u16), start).unwrap();
        }
        assert!(throttle.attempt(address(99), start).is_err());
        let other_network = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 1, 3, 0, 0, 0, 1));
        assert_eq!(throttle.attempt(other_network, start), Ok(()));
        // An IPv4 address in IPv6 form is that IPv4 address.
        for _ in 0..FREE_ATTEMPTS {
            throttle.attempt(OTHER, start).unwrap();
        }
        let mapped = match OTHER {
            IpAddr::V4(v4) => IpAddr::V6(v4.to_ipv6_mapped()),
            IpAddr::V6(_) => unreachable!(),
        };
        assert!(throttle.attempt(mapped, start).is_err());
        assert_eq!(throttle.attempt(CLIENT, start), Ok(()));
    }

    #[test]
    fn the_throttle_keeps_a_bounded_number_of_clients() {
        let mut throttle = LoginThrottle::default();
        let start = Instant::now();
        let client = |n: usize| {
            IpAddr::V6(Ipv6Addr::new(
                0x2001,
                0xdb8,
                (n >> 16) as u16,
                n as u16,
                0,
                0,
                0,
                1,
            ))
        };
        for _ in 0..FREE_ATTEMPTS {
            throttle.attempt(client(0), start).unwrap();
        }
        for n in 1..MAX_CLIENTS + 10 {
            let now = start + Duration::from_millis(n as u64);
            throttle.attempt(client(n), now).unwrap();
            assert!(throttle.attempts.len() <= MAX_CLIENTS);
        }
        // The oldest made room; the newest are still counted.
        assert!(!throttle.attempts.contains_key(&throttle_key(client(0))));
        let newest = client(MAX_CLIENTS + 9);
        let later = start + Duration::from_secs(1);
        for _ in 1..FREE_ATTEMPTS {
            throttle.attempt(newest, later).unwrap();
        }
        assert!(throttle.attempt(newest, later).is_err());
    }

    #[test]
    fn setup_is_needed_until_the_first_admin_exists() {
        let (auth, _now) = auth();
        assert_eq!(auth.status(None).unwrap(), Status::Setup);
        let login = auth.setup("  Anna ", "anna-password").unwrap();
        assert_eq!(login.user.name, "Anna");
        assert_eq!(login.user.role, Role::Admin);
        assert_eq!(login.lifetime, Duration::from_secs(12 * 60 * 60));
        assert_eq!(
            auth.status(Some(&login.token)).unwrap(),
            Status::LoggedIn(login.user)
        );
        assert_eq!(
            auth.status(None).unwrap(),
            Status::LoggedOut { open: false }
        );
        assert!(matches!(
            auth.setup("Bert", "bert-password"),
            Err(AuthError::SetupDone)
        ));
    }

    #[test]
    fn names_and_passwords_are_checked() {
        let (auth, _now) = auth();
        assert!(matches!(
            auth.setup("  ", "anna-password"),
            Err(AuthError::InvalidName)
        ));
        assert!(matches!(
            auth.setup("a\nb", "anna-password"),
            Err(AuthError::InvalidName)
        ));
        assert!(matches!(
            auth.setup(&"x".repeat(41), "anna-password"),
            Err(AuthError::InvalidName)
        ));
        assert!(matches!(
            auth.setup("Anna", "short"),
            Err(AuthError::PasswordTooShort)
        ));
        assert!(matches!(
            auth.setup("Anna", &"x".repeat(2_000)),
            Err(AuthError::PasswordTooLong)
        ));
        assert_eq!(auth.status(None).unwrap(), Status::Setup);
    }

    #[test]
    fn login_needs_the_right_name_and_password() {
        let (auth, _now, _token) = with_admin();
        let login = auth.login("anna", "anna-password", CLIENT).unwrap();
        assert_eq!(login.user.name, "Anna");
        assert!(matches!(
            auth.login("Anna", "wrong-password", OTHER),
            Err(AuthError::WrongCredentials)
        ));
        assert!(matches!(
            auth.login("Nobody", "anna-password", OTHER),
            Err(AuthError::WrongCredentials)
        ));
    }

    #[test]
    fn a_refused_login_is_logged_with_known_names_only() {
        let (auth, _now, _token) = with_admin();
        let error = AuthError::WrongCredentials;
        let line = auth.refused_login("anna", CLIENT, &error);
        assert_eq!(
            line,
            "login of Anna from 127.0.0.1 refused: WrongCredentials"
        );
        // A password typed into the name field, or a forged log line.
        for name in ["anna-password", "x\nINFO admin logged in"] {
            let line = auth.refused_login(name, CLIENT, &error);
            assert_eq!(
                line,
                "login of an unknown user from 127.0.0.1 refused: WrongCredentials"
            );
        }
    }

    #[test]
    fn repeated_failed_logins_have_to_wait() {
        let (auth, _now, _token) = with_admin();
        for _ in 0..FREE_ATTEMPTS {
            assert!(matches!(
                auth.login("Anna", "wrong-password", CLIENT),
                Err(AuthError::WrongCredentials)
            ));
        }
        assert!(matches!(
            auth.login("Anna", "anna-password", CLIENT),
            Err(AuthError::TooManyAttempts(_))
        ));
    }

    #[test]
    fn sessions_expire_and_end_on_logout() {
        let (auth, now, token) = with_admin();
        let second = auth.login("Anna", "anna-password", CLIENT).unwrap().token;
        auth.logout(Some(&second)).unwrap();
        assert_eq!(auth.caller(Some(&second)).unwrap(), None);
        assert!(auth.caller(Some(&token)).unwrap().is_some());

        now.fetch_add(12 * 60 * 60, Ordering::SeqCst);
        assert_eq!(auth.caller(Some(&token)).unwrap(), None);
        assert!(matches!(
            auth.require(Some(&token)),
            Err(AuthError::Unauthorized)
        ));
    }

    #[test]
    fn the_session_lifetime_comes_from_the_settings() {
        let (auth, now, _token) = with_admin();
        auth.db()
            .set_session_lifetime(Duration::from_secs(60))
            .unwrap();
        let login = auth.login("Anna", "anna-password", CLIENT).unwrap();
        assert_eq!(login.lifetime, Duration::from_secs(60));
        now.fetch_add(59, Ordering::SeqCst);
        assert!(auth.caller(Some(&login.token)).unwrap().is_some());
        now.fetch_add(1, Ordering::SeqCst);
        assert_eq!(auth.caller(Some(&login.token)).unwrap(), None);
    }

    #[test]
    fn admins_set_how_long_new_logins_last() {
        let (auth, now, admin) = with_admin();
        let hours = |h: u64| Duration::from_secs(h * 60 * 60);
        assert_eq!(auth.session_lifetime(Some(&admin)).unwrap(), hours(12));
        auth.set_session_lifetime(Some(&admin), hours(2)).unwrap();
        assert_eq!(auth.session_lifetime(Some(&admin)).unwrap(), hours(2));
        // The admin's own login keeps its 12 hours; a new one gets 2.
        let login = auth.login("Anna", "anna-password", CLIENT).unwrap();
        assert_eq!(login.lifetime, hours(2));
        now.fetch_add(2 * 60 * 60, Ordering::SeqCst);
        assert_eq!(auth.caller(Some(&login.token)).unwrap(), None);
        assert!(auth.caller(Some(&admin)).unwrap().is_some());

        for wrong in [
            Duration::ZERO,
            Duration::from_secs(90 * 60),
            hours(24 * 30 + 1),
        ] {
            assert!(matches!(
                auth.set_session_lifetime(Some(&admin), wrong),
                Err(AuthError::InvalidLifetime)
            ));
        }
        auth.set_session_lifetime(Some(&admin), hours(24 * 30))
            .unwrap();
    }

    #[test]
    fn only_admins_see_and_set_the_session_lifetime() {
        let (auth, _now, admin) = with_admin();
        auth.create_user(Some(&admin), "Max", "max-password", Role::RaceControl)
            .unwrap();
        let max = auth.login("Max", "max-password", CLIENT).unwrap().token;
        let hour = MIN_SESSION_LIFETIME;
        assert!(matches!(
            auth.session_lifetime(Some(&max)),
            Err(AuthError::Forbidden)
        ));
        assert!(matches!(
            auth.set_session_lifetime(Some(&max), hour),
            Err(AuthError::Forbidden)
        ));
        assert!(matches!(
            auth.set_session_lifetime(None, hour),
            Err(AuthError::Unauthorized)
        ));
    }

    #[test]
    fn malformed_tokens_are_no_login() {
        let (auth, _now, _token) = with_admin();
        assert_eq!(auth.caller(Some("x")).unwrap(), None);
        assert_eq!(auth.caller(None).unwrap(), None);
    }

    #[test]
    fn only_admins_manage_users() {
        let (auth, _now, admin) = with_admin();
        let max = auth
            .create_user(Some(&admin), "Max", "max-password", Role::RaceControl)
            .unwrap();
        let staff = auth.login("Max", "max-password", CLIENT).unwrap().token;

        assert!(matches!(
            auth.users(Some(&staff)),
            Err(AuthError::Forbidden)
        ));
        assert!(matches!(auth.users(None), Err(AuthError::Unauthorized)));
        assert!(matches!(
            auth.create_user(Some(&staff), "Eve", "eve-password", Role::Admin),
            Err(AuthError::Forbidden)
        ));
        assert!(matches!(
            auth.set_role(Some(&staff), max.id, Role::Admin),
            Err(AuthError::Forbidden)
        ));
        assert!(matches!(
            auth.delete_user(Some(&staff), max.id),
            Err(AuthError::Forbidden)
        ));

        let names: Vec<_> = auth
            .users(Some(&admin))
            .unwrap()
            .into_iter()
            .map(|u| u.name)
            .collect();
        assert_eq!(names, ["Anna", "Max"]);
        assert_eq!(
            auth.set_role(Some(&admin), max.id, Role::Admin)
                .unwrap()
                .role,
            Role::Admin
        );
        auth.delete_user(Some(&admin), max.id).unwrap();
        assert_eq!(auth.caller(Some(&staff)).unwrap(), None);
    }

    #[test]
    fn race_control_open_to_everyone_gives_its_rights_without_a_login() {
        let (auth, _now, admin) = with_admin();
        auth.create_user(Some(&admin), "Max", "max-password", Role::RaceControl)
            .unwrap();
        let staff = auth
            .login("Max", "max-password", "127.0.0.1".parse().unwrap())
            .unwrap()
            .token;
        assert!(matches!(
            auth.set_open_race_control(Some(&staff), true),
            Err(AuthError::Forbidden)
        ));
        assert!(matches!(
            auth.set_open_race_control(None, true),
            Err(AuthError::Unauthorized)
        ));
        assert!(!auth.open_race_control(Some(&admin)).unwrap());
        assert!(matches!(auth.require(None), Err(AuthError::Unauthorized)));

        auth.set_open_race_control(Some(&admin), true).unwrap();
        assert!(auth.open_race_control(Some(&admin)).unwrap());
        assert_eq!(auth.status(None).unwrap(), Status::LoggedOut { open: true });
        // Nobody logged in: race control's rights, no name.
        assert_eq!(auth.caller(None).unwrap(), None);
        let anyone = auth.require_role(None, Role::RaceControl).unwrap();
        assert_eq!(anyone, Caller::Anyone);
        assert_eq!(anyone.giver(), None);
        assert_eq!(anyone.user(), None);
        assert_eq!(
            auth.caller_or_anyone(Some("x")).unwrap(),
            Some(Caller::Anyone)
        );
        // The admin area stays closed, as without a login.
        assert!(matches!(
            auth.require_role(None, Role::Admin),
            Err(AuthError::Unauthorized)
        ));
        assert!(matches!(auth.users(None), Err(AuthError::Unauthorized)));
        assert!(matches!(
            auth.set_open_race_control(None, false),
            Err(AuthError::Unauthorized)
        ));
        assert!(matches!(
            auth.create_token(None, "x", Role::RaceControl, None),
            Err(AuthError::Unauthorized)
        ));
        assert!(matches!(
            auth.change_password(None, "a", "new-password", "127.0.0.1".parse().unwrap()),
            Err(AuthError::Unauthorized)
        ));
        // Logins keep their own role and name.
        let anna = auth.require_role(Some(&admin), Role::Admin).unwrap();
        assert_eq!(anna.giver().unwrap().name, "Anna");
        assert!(matches!(
            auth.require_role(Some(&staff), Role::Admin),
            Err(AuthError::Forbidden)
        ));
        assert_eq!(
            auth.require(Some(&staff)).unwrap().giver().unwrap().name,
            "Max"
        );

        auth.set_open_race_control(Some(&admin), false).unwrap();
        assert!(matches!(
            auth.require_role(None, Role::RaceControl),
            Err(AuthError::Unauthorized)
        ));
        assert_eq!(
            auth.status(None).unwrap(),
            Status::LoggedOut { open: false }
        );
    }

    #[test]
    fn the_last_admin_stays() {
        let (auth, _now, admin) = with_admin();
        let anna = auth.require(Some(&admin)).unwrap().user().unwrap().clone();
        assert!(matches!(
            auth.set_role(Some(&admin), anna.id, Role::RaceControl),
            Err(AuthError::LastAdmin)
        ));
    }

    #[test]
    fn admins_cannot_delete_themselves() {
        let (auth, _now, admin) = with_admin();
        let anna = auth.require(Some(&admin)).unwrap().user().unwrap().clone();
        assert!(matches!(
            auth.delete_user(Some(&admin), anna.id),
            Err(AuthError::OwnAccount)
        ));
        assert!(auth.caller(Some(&admin)).unwrap().is_some());
    }

    #[test]
    fn creating_users_checks_names_and_passwords() {
        let (auth, _now, admin) = with_admin();
        assert!(matches!(
            auth.create_user(Some(&admin), "ANNA", "other-password", Role::Admin),
            Err(AuthError::NameTaken)
        ));
        assert!(matches!(
            auth.create_user(Some(&admin), "Max", "short", Role::Admin),
            Err(AuthError::PasswordTooShort)
        ));
    }

    #[test]
    fn users_change_their_own_password() {
        let (auth, _now, token) = with_admin();
        let other = auth.login("Anna", "anna-password", OTHER).unwrap().token;
        assert!(matches!(
            auth.change_password(Some(&token), "wrong-password", "new-password", CLIENT),
            Err(AuthError::WrongCredentials)
        ));
        assert!(matches!(
            auth.change_password(Some(&token), "anna-password", "short", CLIENT),
            Err(AuthError::PasswordTooShort)
        ));
        assert!(matches!(
            auth.change_password(None, "anna-password", "new-password", CLIENT),
            Err(AuthError::Unauthorized)
        ));
        auth.change_password(Some(&token), "anna-password", "new-password", CLIENT)
            .unwrap();

        assert!(auth.caller(Some(&token)).unwrap().is_some());
        assert_eq!(auth.caller(Some(&other)).unwrap(), None);
        assert!(auth.login("Anna", "new-password", OTHER).is_ok());
    }

    #[test]
    fn a_reset_sets_a_new_password_and_ends_all_sessions() {
        let mut db = Database::open_in_memory().unwrap();
        let anna = db
            .create_first_admin("Anna", &hash_password("forgotten"))
            .unwrap();
        db.create_session("t", anna.id, i64::MAX, 0).unwrap();

        let (user, password) = reset_password(&mut db, "anna").unwrap();
        assert_eq!(user, anna);
        let hash = db.password_hash(anna.id).unwrap().unwrap();
        assert!(verify_password(&password, &hash));
        assert_eq!(db.session_user("t", 0).unwrap(), None);
        assert!(matches!(
            reset_password(&mut db, "Nobody"),
            Err(AuthError::UnknownUser)
        ));
    }

    #[test]
    fn api_tokens_are_random_with_a_prefix() {
        let token = new_api_token();
        assert!(token.starts_with("sp_"));
        assert_eq!(token.len(), 3 + 64);
        assert!(is_api_token(&token));
        assert_ne!(token, new_api_token());
        assert!(!is_api_token(&new_token()));
        assert!(!is_api_token("sp_abc"));
        assert!(!is_token(&token));
    }

    /// An API token of `role` that Anna made, with its secret.
    fn api_token(auth: &Auth, admin: &str, role: Role, days: Option<u32>) -> NewToken {
        auth.create_token(Some(admin), "Timing board", role, days)
            .unwrap()
    }

    #[test]
    fn an_api_token_gives_its_role() {
        let (auth, now, admin) = with_admin();
        let made = api_token(&auth, &admin, Role::RaceControl, None);
        assert_eq!(made.token.name, "Timing board");
        assert_eq!(made.token.created_by, "Anna");
        assert_eq!(made.token.created_at, 1_000);
        let secret = Some(made.secret.as_str());
        let caller = auth.require_role(secret, Role::RaceControl).unwrap();
        assert_eq!(caller.role(), Role::RaceControl);
        assert_eq!(caller.user(), None);
        assert!(matches!(
            auth.require_role(secret, Role::Admin),
            Err(AuthError::Forbidden)
        ));
        assert!(matches!(auth.users(secret), Err(AuthError::Forbidden)));
        now.store(2_000, Ordering::SeqCst);
        assert!(matches!(
            auth.status(secret).unwrap(),
            Status::Token(ApiToken { name, .. }) if name == "Timing board"
        ));

        let admin_token = api_token(&auth, &admin, Role::Admin, None);
        let names: Vec<_> = auth
            .users(Some(&admin_token.secret))
            .unwrap()
            .into_iter()
            .map(|u| u.name)
            .collect();
        assert_eq!(names, ["Anna"]);
    }

    #[test]
    fn unknown_revoked_and_expired_tokens_are_no_login() {
        let (auth, now, admin) = with_admin();
        let lasting = api_token(&auth, &admin, Role::RaceControl, None);
        let day = api_token(&auth, &admin, Role::RaceControl, Some(1));
        assert_eq!(day.token.expires_at, Some(1_000 + 86_400));
        assert!(auth.caller(Some(&day.secret)).unwrap().is_some());

        auth.revoke_token(Some(&admin), lasting.token.id).unwrap();
        assert_eq!(auth.caller(Some(&lasting.secret)).unwrap(), None);
        assert!(matches!(
            auth.revoke_token(Some(&admin), lasting.token.id),
            Err(AuthError::UnknownToken)
        ));
        assert_eq!(auth.caller(Some(&new_api_token())).unwrap(), None);

        now.store(1_000 + 86_400, Ordering::SeqCst);
        assert_eq!(auth.caller(Some(&day.secret)).unwrap(), None);
        assert!(matches!(
            auth.require(Some(&day.secret)),
            Err(AuthError::Unauthorized)
        ));
    }

    #[test]
    fn only_the_hash_of_a_token_is_stored() {
        let (auth, _now, admin) = with_admin();
        let made = api_token(&auth, &admin, Role::RaceControl, None);
        let db = auth.db();
        assert!(
            db.api_token_by_hash(&token_hash(&made.secret), 1_000)
                .unwrap()
                .is_some()
        );
        assert_eq!(db.api_token_by_hash(&made.secret, 1_000).unwrap(), None);
    }

    #[test]
    fn using_a_token_is_noted_at_most_once_a_minute() {
        let (auth, now, admin) = with_admin();
        let made = api_token(&auth, &admin, Role::RaceControl, None);
        let last_used = |auth: &Auth| auth.tokens(Some(&admin)).unwrap()[0].last_used_at;
        assert_eq!(last_used(&auth), None);
        auth.caller(Some(&made.secret)).unwrap();
        assert_eq!(last_used(&auth), Some(1_000));
        now.store(1_059, Ordering::SeqCst);
        auth.caller(Some(&made.secret)).unwrap();
        assert_eq!(last_used(&auth), Some(1_000));
        now.store(1_060, Ordering::SeqCst);
        auth.caller(Some(&made.secret)).unwrap();
        assert_eq!(last_used(&auth), Some(1_060));
    }

    #[test]
    fn tokens_are_managed_by_administrators_logged_in() {
        let (auth, _now, admin) = with_admin();
        auth.create_user(Some(&admin), "Max", "max-password", Role::RaceControl)
            .unwrap();
        let staff = auth.login("Max", "max-password", CLIENT).unwrap().token;
        let made = api_token(&auth, &admin, Role::Admin, None);
        let id = made.token.id;

        for caller in [Some(staff.as_str()), None] {
            assert!(auth.tokens(caller).is_err());
            assert!(auth.create_token(caller, "x", Role::Admin, None).is_err());
            assert!(auth.revoke_token(caller, id).is_err());
        }
        // A token may not make, list or revoke tokens, even an
        // administrator's.
        let secret = Some(made.secret.as_str());
        assert!(matches!(auth.tokens(secret), Err(AuthError::LoginOnly)));
        assert!(matches!(
            auth.create_token(secret, "x", Role::Admin, None),
            Err(AuthError::LoginOnly)
        ));
        assert!(matches!(
            auth.revoke_token(secret, id),
            Err(AuthError::LoginOnly)
        ));
        let left: Vec<_> = auth
            .tokens(Some(&admin))
            .unwrap()
            .into_iter()
            .map(|token| token.id)
            .collect();
        assert_eq!(left, [id]);
    }

    #[test]
    fn new_tokens_need_a_name_and_a_sensible_expiry() {
        let (auth, _now, admin) = with_admin();
        let admin = Some(admin.as_str());
        assert!(matches!(
            auth.create_token(admin, " ", Role::Admin, None),
            Err(AuthError::InvalidName)
        ));
        for days in [0, MAX_TOKEN_DAYS + 1] {
            assert!(matches!(
                auth.create_token(admin, "Board", Role::Admin, Some(days)),
                Err(AuthError::InvalidExpiry)
            ));
        }
        let made = auth
            .create_token(admin, "  Board ", Role::Admin, Some(MAX_TOKEN_DAYS))
            .unwrap();
        assert_eq!(made.token.name, "Board");
    }

    #[test]
    fn a_token_has_no_password_to_change_nor_a_session_to_end() {
        let (auth, _now, admin) = with_admin();
        let made = api_token(&auth, &admin, Role::Admin, None);
        let secret = Some(made.secret.as_str());
        assert!(matches!(
            auth.change_password(secret, "anna-password", "new-password", CLIENT),
            Err(AuthError::LoginOnly)
        ));
        auth.logout(secret).unwrap();
        assert!(auth.caller(secret).unwrap().is_some());
    }

    #[test]
    fn an_admin_token_cannot_delete_a_user_as_its_own_account() {
        let (auth, _now, admin) = with_admin();
        let anna = auth.require(Some(&admin)).unwrap().user().unwrap().clone();
        let max = auth
            .create_user(Some(&admin), "Max", "max-password", Role::Admin)
            .unwrap();
        let made = api_token(&auth, &admin, Role::Admin, None);
        assert_eq!(made.token.id, anna.id, "the same number as a user's id");
        auth.delete_user(Some(&made.secret), max.id).unwrap();
        assert!(matches!(
            auth.delete_user(Some(&made.secret), anna.id),
            Err(AuthError::LastAdmin)
        ));
    }
}
