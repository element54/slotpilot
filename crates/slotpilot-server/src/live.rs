//! Live data over the WebSocket `/ws`: every client (browsers and other
//! programs) gets the messages for all and sends its commands.
//!
//! A connection can die without either side hearing of it, e.g. when the
//! WiFi stalls. So the service sends a `heartbeat` every two seconds, from
//! which a display tells silence from a race in which nothing happens, and
//! with it a WebSocket ping, which clients answer by themselves. A client
//! that takes or answers nothing for long is dropped.

use std::collections::VecDeque;
use std::fmt;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use axum::extract::rejection::QueryRejection;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::get;
use serde::Deserialize;
use tokio::time::{Instant, MissedTickBehavior};

use crate::api::{websocket_credential, websocket_open_counts};
use crate::app::{App, Feed, Sender, error_json, heartbeat_json, to_json};
use crate::auth::Auth;
use crate::protocol::{AnnouncementDto, ClientMessage, ErrorCode, ReplayScope, ServerMessage};
use crate::replay::{ReplayChange, ReplayPlayer};

/// The times of a connection; shorter in tests.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// How often a heartbeat and a ping are sent. Displays take a
    /// connection for dead after three of them (`SILENCE_LIMIT_MS` in the
    /// UI's `connection.svelte.ts`).
    pub heartbeat: Duration,
    /// How long a client may say nothing, not even answer a ping, and how
    /// long one message may take to send. Long enough for a program that
    /// does not read for a while; displays give up much sooner and connect
    /// anew, so this only frees what a dead connection holds.
    pub patience: Duration,
    /// How long a ping to a display may go unanswered before its commands
    /// are too late: they were held up on the way, and whoever gave one
    /// may have given up on it.
    pub late: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            heartbeat: Duration::from_secs(2),
            patience: Duration::from_secs(30),
            late: Duration::from_secs(3),
        }
    }
}

/// Shared state of the WebSocket route.
#[derive(Clone)]
struct Service {
    app: App,
    auth: Auth,
    timing: Timing,
}

/// The route `/ws`. Must be served with the clients' addresses
/// (`ConnectInfo`).
pub fn router(app: App, auth: Auth, timing: Timing) -> Router {
    Router::new()
        .route("/ws", get(websocket))
        .with_state(Service { app, auth, timing })
}

#[derive(Deserialize)]
struct Params {
    /// How the client names itself, e.g. `control` or `sport 1,2`.
    display: Option<String>,
    /// A saved result this display replays for itself instead of the race;
    /// 0 for the sample race.
    replay: Option<i64>,
    /// Where its replay begins, how fast and whether paused, e.g. when
    /// connecting anew.
    at_ms: Option<u64>,
    speed: Option<u32>,
    paused: Option<bool>,
}

/// How often a display's own replay moves on.
const REPLAY_FRAME: Duration = Duration::from_millis(100);

/// A replay a display asked for when connecting.
#[derive(Debug, Clone, Copy)]
struct OwnReplay {
    result: i64,
    change: ReplayChange,
}

/// The longest name of a display, in characters: the same as for latency.
const MAX_NAME: usize = crate::latency::MAX_DISPLAY_NAME;

/// The largest message (and frame) a client may send, in bytes; a larger
/// one ends the connection. The largest command, the entrants of a race in
/// heats, takes well under 100 bytes for each of them.
const MAX_MESSAGE: usize = 64 * 1024;

/// The name a client gave, fit for a line of the log; `None` without one.
fn display_name(given: &str) -> Option<String> {
    let name: String = given
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

async fn websocket(
    upgrade: WebSocketUpgrade,
    headers: HeaderMap,
    ConnectInfo(address): ConnectInfo<SocketAddr>,
    params: Result<Query<Params>, QueryRejection>,
    State(service): State<Service>,
) -> Response {
    // Every browser gets the snapshots. Changes need the login that came
    // with the upgrade: an API token from any program, the login cookie
    // only from pages of this service.
    let token = websocket_credential(&headers);
    // Race control open to everyone counts for programs and the service's
    // own pages, not for a page of another site a browser has open.
    let open_counts = websocket_open_counts(&headers);
    let params = params.ok().map(|Query(params)| params);
    let own_replay = params.as_ref().and_then(|params| {
        Some(OwnReplay {
            result: params.replay?,
            change: ReplayChange {
                speed: params.speed,
                paused: params.paused,
                at_ms: params.at_ms,
            },
        })
    });
    let display = params.and_then(|params| display_name(&params.display?));
    let upgrade = upgrade
        .max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE);
    upgrade.on_upgrade(move |socket| {
        Client {
            socket,
            service,
            token,
            open_counts,
            address,
            display,
            own_replay,
            unanswered: VecDeque::new(),
            pings: 0,
            silent: 0,
        }
        .run()
    })
}

/// Why a connection ended, as the log says it.
#[derive(Debug)]
enum End {
    /// The client closed it, with a code and a reason if it gave them.
    Closed(Option<CloseFrame>),
    /// It ended without a word from the client.
    Gone,
    Failed(axum::Error),
    /// The client did not even answer pings.
    NoAnswer(Duration),
    /// The client took no more data.
    SendTimedOut(Duration),
    /// Nothing more is sent: the service ends.
    Over,
    /// What the client gets first could not be made.
    NoFeed,
}

impl fmt::Display for End {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            End::Closed(None) => write!(f, "closed by the client without a code"),
            End::Closed(Some(CloseFrame { code, reason })) if reason.is_empty() => {
                write!(f, "closed by the client, code {code}")
            }
            // The client's own text: escaped, so it stays on the line.
            End::Closed(Some(CloseFrame { code, reason })) => {
                write!(f, "closed by the client, code {code} {:?}", &**reason)
            }
            End::Gone => write!(f, "ended without a close"),
            End::Failed(error) => write!(f, "failed: {error}"),
            End::NoAnswer(time) => write!(f, "no answer for {} s", time.as_secs_f32()),
            End::SendTimedOut(time) => {
                write!(f, "a message was not taken within {} s", time.as_secs_f32())
            }
            End::Over => write!(f, "the service ends"),
            End::NoFeed => write!(f, "its first data could not be made"),
        }
    }
}

/// One client and its connection.
struct Client {
    socket: WebSocket,
    service: Service,
    /// The browser's session or the program's API token, checked again for
    /// every message (so a revoked token counts no more).
    token: Option<String>,
    /// Whether race control open to everyone without a login counts for
    /// this connection: not for one from a page of another site.
    open_counts: bool,
    address: SocketAddr,
    display: Option<String>,
    /// The saved result (or 0, the sample race) this display replays for
    /// itself, if it asked.
    own_replay: Option<OwnReplay>,
    /// The pings not answered yet, the oldest first: number and when sent.
    unanswered: VecDeque<(u64, Instant)>,
    /// How many pings were sent.
    pings: u64,
    /// How many pings were sent since the client was last heard. Counted,
    /// not timed, so a machine that slept does not drop its clients.
    silent: u32,
}

impl Client {
    /// Serves the client until the connection ends, with a line in the log
    /// at the start and at the end.
    async fn run(mut self) {
        let address = self.address;
        let name = self
            .display
            .as_deref()
            .unwrap_or("no name given")
            .to_owned();
        tracing::info!("live data: {address} ({name}) connected");
        let since = Instant::now();
        let mut missed = 0;
        let end = match self.serve(&mut missed).await {
            Ok(never) => match never {},
            Err(end) => end,
        };
        let missed = match missed {
            0 => String::new(),
            missed => format!(", missed {missed} messages"),
        };
        tracing::info!(
            "live data: {address} ({name}) disconnected after {:.1} s: {end}{missed}",
            since.elapsed().as_secs_f32()
        );
    }

    /// Sends the status, every snapshot and the other messages for all
    /// clients, and handles the client's messages. `missed` counts the
    /// messages the client was too slow for.
    async fn serve(&mut self, missed: &mut u64) -> Result<std::convert::Infallible, End> {
        if let Some(own) = self.own_replay {
            return self.serve_replay(own).await;
        }
        let mut feed = feed_of(&self.service.app).await?;
        let heartbeat = self.service.timing.heartbeat;
        let mut beat = tokio::time::interval_at(Instant::now() + heartbeat, heartbeat);
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                update = feed.next() => {
                    *missed = feed.missed();
                    self.send(Message::Text(update.ok_or(End::Over)?.into())).await?;
                }
                message = self.socket.recv() => {
                    let message = message.ok_or(End::Gone)?.map_err(End::Failed)?;
                    self.silent = 0;
                    self.receive(message).await?;
                }
                _ = beat.tick() => self.beat().await?,
            }
        }
    }

    /// Serves a display that replays a saved result (or the sample race)
    /// for itself: the
    /// status (and its changes), then its own replay ten times a second
    /// while it plays, with its announcements, and whenever the display
    /// steers it. Nothing of the race; no other command is taken.
    async fn serve_replay(&mut self, own: OwnReplay) -> Result<std::convert::Infallible, End> {
        let app = self.service.app.clone();
        let mut feed = feed_of(&app).await?;
        self.send(Message::Text(app.status_json().into())).await?;
        let built = tokio::task::spawn_blocking(move || app.own_replay(own.result))
            .await
            .unwrap_or(Err(ErrorCode::NotAllowed));
        let mut player = match built {
            Ok(replay) => {
                let mut player = ReplayPlayer::new(replay, Instant::now().into_std());
                let _ = player.change(own.change, Instant::now().into_std());
                Some(player)
            }
            Err(code) => {
                self.send(Message::Text(error_json(code).into())).await?;
                None
            }
        };
        if let Some(player) = &player {
            self.send(Message::Text(replay_json(player, Vec::new()).into()))
                .await?;
        }
        let heartbeat = self.service.timing.heartbeat;
        let mut beat = tokio::time::interval_at(Instant::now() + heartbeat, heartbeat);
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut frames = tokio::time::interval(REPLAY_FRAME);
        frames.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                update = feed.next() => {
                    let update = update.ok_or(End::Over)?;
                    // Only the status: the speech settings apply.
                    if update.starts_with(r#"{"type":"status""#) {
                        self.send(Message::Text(update.into())).await?;
                    }
                }
                message = self.socket.recv() => {
                    let message = message.ok_or(End::Gone)?.map_err(End::Failed)?;
                    self.silent = 0;
                    match message {
                        Message::Text(text) => {
                            let answer = match (serde_json::from_str(&text), player.as_mut()) {
                                (Ok(ClientMessage::ReplayControl { speed, paused, at_ms }), Some(player)) => {
                                    let change = ReplayChange { speed, paused, at_ms };
                                    match player.change(change, Instant::now().into_std()) {
                                        Ok(()) => replay_json(player, Vec::new()),
                                        Err(code) => error_json(code),
                                    }
                                }
                                (Ok(ClientMessage::ProbeAck { .. }), _) => continue,
                                (Ok(_), _) => error_json(ErrorCode::NotAllowed),
                                (Err(_), _) => error_json(ErrorCode::BadMessage),
                            };
                            self.send(Message::Text(answer.into())).await?;
                        }
                        other => self.receive(other).await?,
                    }
                }
                _ = frames.tick() => {
                    let Some(player) = player.as_mut() else { continue };
                    if player.paused() {
                        continue;
                    }
                    let events = player.advance(Instant::now().into_std());
                    let frame = replay_json(player, events);
                    self.send(Message::Text(frame.into())).await?;
                }
                _ = beat.tick() => self.beat().await?,
            }
        }
    }

    /// Sends one message, but waits no longer than the client deserves: a
    /// send to a stalled client would block for minutes.
    async fn send(&mut self, message: Message) -> Result<(), End> {
        let patience = self.service.timing.patience;
        match tokio::time::timeout(patience, self.socket.send(message)).await {
            Ok(sent) => sent.map_err(End::Failed),
            Err(_) => Err(End::SendTimedOut(patience)),
        }
    }

    /// Sends the heartbeat and a ping, unless the client has been silent
    /// for too long.
    async fn beat(&mut self) -> Result<(), End> {
        let Timing {
            heartbeat,
            patience,
            ..
        } = self.service.timing;
        if heartbeat * self.silent >= patience {
            return Err(End::NoAnswer(patience));
        }
        self.silent += 1;
        self.pings += 1;
        // A client that sends but never answers pings adds no more here.
        if heartbeat * (self.unanswered.len() as u32) < patience {
            self.unanswered.push_back((self.pings, Instant::now()));
        }
        self.send(Message::Text(heartbeat_json().into())).await?;
        let number = self.pings.to_be_bytes().to_vec();
        self.send(Message::Ping(number.into())).await
    }

    async fn receive(&mut self, message: Message) -> Result<(), End> {
        match message {
            Message::Text(text) => {
                if let Err(code) = self.command(text.to_string()).await {
                    self.send(Message::Text(error_json(code).into())).await?;
                }
                Ok(())
            }
            Message::Pong(number) => {
                // A pong also answers the pings before it.
                if let Ok(number) = <[u8; 8]>::try_from(&number[..]) {
                    let number = u64::from_be_bytes(number);
                    while self.unanswered.front().is_some_and(|(n, _)| *n <= number) {
                        self.unanswered.pop_front();
                    }
                }
                Ok(())
            }
            Message::Close(frame) => Err(End::Closed(frame)),
            Message::Ping(_) | Message::Binary(_) => Ok(()),
        }
    }

    /// Checks the login and hands the command to the app, which locks the
    /// session and writes the database: on a thread for blocking work, so
    /// that a long wait for the database holds up no other client.
    async fn command(&mut self, text: String) -> Result<(), ErrorCode> {
        if self.is_late() && !may_be_late(&text) {
            tracing::info!(
                "live data: refused a command of {} that came too late",
                self.address
            );
            return Err(ErrorCode::TooLate);
        }
        let Service { app, auth, .. } = &self.service;
        let (app, auth) = (app.clone(), auth.clone());
        let token = self.token.clone();
        let open_counts = self.open_counts;
        let handled = tokio::task::spawn_blocking(move || {
            let token = token.as_deref();
            let caller = if open_counts {
                auth.caller_or_anyone(token)
            } else {
                auth.caller(token)
            };
            let caller = match caller {
                Ok(caller) => caller,
                Err(error) => {
                    tracing::error!("cannot check the login: {error:?}");
                    None
                }
            };
            app.handle(&text, Sender::of(caller.as_ref()))
        })
        .await;
        match handled {
            Ok(outcome) => outcome,
            Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
            // Only at the shutdown.
            Err(_) => Err(ErrorCode::NotAllowed),
        }
    }

    /// Whether what comes from this display now was held up on the way: a
    /// ping sent a while ago is not answered yet, though browsers do so at
    /// once. Other programs may answer when they please.
    fn is_late(&self) -> bool {
        self.display.is_some()
            && self
                .unanswered
                .front()
                .is_some_and(|(_, sent)| sent.elapsed() > self.service.timing.late)
    }
}

/// What a new client gets, made on a thread for blocking work, since it
/// waits for a publish under way. Should making it fail, only this client's
/// connection ends, which the client opens again.
async fn feed_of(app: &App) -> Result<Feed, End> {
    let app = app.clone();
    tokio::task::spawn_blocking(move || app.feed())
        .await
        .map_err(|error| {
            tracing::error!("cannot make the live data for a client: {error}");
            End::NoFeed
        })
}

/// A display's own replay as the message `replay`.
fn replay_json(player: &ReplayPlayer, events: Vec<AnnouncementDto>) -> String {
    to_json(&ServerMessage::Replay {
        replay: Some(Box::new(player.dto(ReplayScope::Own, events))),
    })
}

/// Whether a message counts however late it comes: chaos, since stopping
/// the cars is always safe, and answers to probes.
fn may_be_late(text: &str) -> bool {
    matches!(
        serde_json::from_str(text),
        Ok(ClientMessage::Chaos | ClientMessage::ProbeAck { .. })
    )
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use slotpilot_store::{Database, Role};
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpStream;
    use tokio_tungstenite::tungstenite::Message as WsMessage;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::protocol::CloseFrame;
    use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
    use tracing_subscriber::layer::SubscriberExt;

    // The client here is the test's, `CloseFrame` its library's.
    use super::{App, Auth, MAX_NAME, SocketAddr, Timing, display_name, router};
    use crate::api;
    use crate::app::tests::{app_on, snapshot};
    use crate::logging::{self, LogBuffer};

    /// The test's end of a WebSocket.
    type Client = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;

    /// The WebSocket of a service on a free port, with the administrator
    /// Anna's login and an API token of race control.
    struct Fixture {
        app: App,
        auth: Auth,
        addr: SocketAddr,
        admin: String,
        bot: String,
        _folder: tempfile::TempDir,
    }

    async fn fixture() -> Fixture {
        fixture_with(Timing::default()).await
    }

    async fn fixture_with(timing: Timing) -> Fixture {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        let auth = Auth::shared(db);
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        let bot = auth
            .create_token(Some(&admin), "Bot", Role::RaceControl, None)
            .unwrap()
            .secret;
        let router = router(app.clone(), auth.clone(), timing)
            .into_make_service_with_connect_info::<SocketAddr>();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await });
        Fixture {
            app,
            auth,
            addr,
            admin,
            bot,
            _folder: folder,
        }
    }

    impl Fixture {
        /// Opens the WebSocket with the given headers on the upgrade.
        async fn connect(&self, headers: &[(&'static str, String)]) -> Client {
            let mut request = format!("ws://{}/ws", self.addr)
                .into_client_request()
                .unwrap();
            for (name, value) in headers {
                request.headers_mut().insert(*name, value.parse().unwrap());
            }
            let (client, _) = tokio_tungstenite::connect_async(request).await.unwrap();
            client
        }

        fn state(&self) -> Value {
            snapshot(&self.app)["state"].clone()
        }
    }

    /// Sends `command` and waits until a snapshot shows the race in
    /// `state` (`None`), or returns the code of the error the service
    /// answered.
    async fn command(client: &mut Client, command: &str, state: &str) -> Option<String> {
        client
            .send(WsMessage::Text(command.to_owned().into()))
            .await
            .unwrap();
        // The service answers an error to the sender only; a command it
        // took shows in a snapshot.
        let wait = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(Ok(message)) = client.next().await {
                let WsMessage::Text(text) = message else {
                    continue;
                };
                let message: Value = serde_json::from_str(&text).unwrap();
                match message["type"].as_str() {
                    Some("error") => return Some(message["code"].as_str().unwrap().to_owned()),
                    Some("snapshot") if message["state"] == state => return None,
                    _ => {}
                }
            }
            panic!("the WebSocket closed");
        });
        wait.await.expect("an answer within 5 s")
    }

    fn bearer(token: &str) -> (&'static str, String) {
        ("authorization", format!("Bearer {token}"))
    }

    const FOREIGN: (&str, &str) = ("origin", "http://overlay.example");

    #[tokio::test]
    async fn a_program_sends_commands_with_an_api_token_from_anywhere() {
        let f = fixture().await;
        let mut client = f
            .connect(&[bearer(&f.bot), (FOREIGN.0, FOREIGN.1.to_owned())])
            .await;
        assert_eq!(
            command(&mut client, r#"{"type": "start"}"#, "running").await,
            None
        );
        assert_eq!(f.state(), "running");

        // Revoked, the token counts no more from the next command on.
        let id = f.auth.tokens(Some(&f.admin)).unwrap()[0].id;
        f.auth.revoke_token(Some(&f.admin), id).unwrap();
        assert_eq!(
            command(&mut client, r#"{"type": "pause"}"#, "paused")
                .await
                .as_deref(),
            Some("unauthorized")
        );
        assert_eq!(f.state(), "running");
    }

    #[tokio::test]
    async fn the_cookie_counts_only_from_pages_of_the_service() {
        let f = fixture().await;
        let cookie = ("cookie", format!("{}={}", api::SESSION_COOKIE, f.admin));
        let mut foreign = f
            .connect(&[cookie.clone(), (FOREIGN.0, FOREIGN.1.to_owned())])
            .await;
        assert_eq!(
            command(&mut foreign, r#"{"type": "start"}"#, "running")
                .await
                .as_deref(),
            Some("unauthorized")
        );
        let own = ("origin", format!("http://{}", f.addr));
        let mut client = f.connect(&[cookie, own]).await;
        assert_eq!(
            command(&mut client, r#"{"type": "start"}"#, "running").await,
            None
        );
    }

    #[tokio::test]
    async fn race_control_open_to_everyone_counts_but_for_pages_of_other_sites() {
        let f = fixture().await;
        f.app.roster().db().set_open_race_control(true).unwrap();
        let mut foreign = f.connect(&[(FOREIGN.0, FOREIGN.1.to_owned())]).await;
        assert_eq!(
            command(&mut foreign, r#"{"type": "start"}"#, "running")
                .await
                .as_deref(),
            Some("unauthorized")
        );
        let own = ("origin", format!("http://{}", f.addr));
        let mut page = f.connect(&[own]).await;
        assert_eq!(
            command(&mut page, r#"{"type": "start"}"#, "running").await,
            None
        );
        // A program without a token.
        let mut program = f.connect(&[]).await;
        assert_eq!(
            command(&mut program, r#"{"type": "pause"}"#, "paused").await,
            None
        );
        // Closed again, from the next command on.
        f.app.roster().db().set_open_race_control(false).unwrap();
        assert_eq!(
            command(&mut page, r#"{"type": "resume"}"#, "running")
                .await
                .as_deref(),
            Some("unauthorized")
        );
    }

    /// Times short enough to wait for.
    fn quick() -> Timing {
        Timing {
            heartbeat: Duration::from_millis(50),
            patience: Duration::from_millis(400),
            late: Duration::from_millis(120),
        }
    }

    /// The log of what this test does, as the file gets it at `info`, while
    /// the guard is kept.
    async fn log() -> (LogBuffer, LogGuard) {
        let turn = logging::tracing_turn().await;
        let log = LogBuffer::default();
        let targets = logging::file_filter(Some("info")).unwrap();
        let subscriber = tracing_subscriber::registry().with(log.layer(targets));
        let guard = tracing::subscriber::set_default(subscriber);
        // A call site another test reached first while this subscriber was
        // put up may have missed it; asked again, it no longer does.
        tracing::callsite::rebuild_interest_cache();
        (log, (guard, turn))
    }

    /// The subscriber of [`log`] and the turn it holds; the subscriber goes
    /// first.
    type LogGuard = (
        tracing::subscriber::DefaultGuard,
        tokio::sync::MutexGuard<'static, ()>,
    );

    /// The first line of `log` with `part`, once it is there.
    async fn line(log: &LogBuffer, part: &str) -> String {
        for _ in 0..500 {
            let found = log
                .lines()
                .into_iter()
                .find(|line| line.text.contains(part));
            if let Some(line) = found {
                return line.text;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("no line with {part:?} in {}", log.text());
    }

    /// Reads messages until one of `kind`, for at most 5 s.
    async fn wait_for(client: &mut Client, kind: &str) -> Value {
        let wait = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(Ok(message)) = client.next().await {
                if let WsMessage::Text(text) = message {
                    let message: Value = serde_json::from_str(&text).unwrap();
                    if message["type"] == kind {
                        return message;
                    }
                }
            }
            panic!("the WebSocket closed");
        });
        wait.await.expect("the message within 5 s")
    }

    /// A client that opens `/ws` by hand and then neither reads nor
    /// answers, as a browser whose WiFi stalled.
    async fn mute(f: &Fixture, query: &str) -> TcpStream {
        let mut stream = TcpStream::connect(f.addr).await.unwrap();
        let request = format!(
            "GET /ws{query} HTTP/1.1\r\nHost: {}\r\nConnection: Upgrade\r\n\
             Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {}\r\n\r\n",
            f.addr, f.bot
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        stream
    }

    /// A text message as a client puts it on the wire, masked with zeros.
    fn frame(text: &str) -> Vec<u8> {
        let mut frame = vec![0x81, 0x80 | u8::try_from(text.len()).unwrap(), 0, 0, 0, 0];
        frame.extend(text.as_bytes());
        frame
    }

    #[tokio::test]
    async fn a_display_replays_a_saved_run_for_itself_without_a_login() {
        let f = fixture().await;
        let result: slotpilot_store::RaceResult = serde_json::from_value(json!({
            "format": "slotpilot.result", "version": 1, "kind": "race", "heat": null,
            "started_at": "2026-12-16T18:00:00Z", "ended_at": "2026-12-16T18:01:00Z",
            "track": {"id": "club", "name": "Club"}, "race_profile": {"id": "gp", "name": "GP"},
            "length": {"kind": "laps", "laps": 1},
            "entries": [{"position": 1, "lane": 1,
                         "driver": {"id": 1, "name": "Anna", "short_name": "ANN"},
                         "car": null, "laps": 1, "time_s": 4.0, "best_lap_s": 4.0,
                         "penalty_s": 0.0, "finished": true, "heats": null, "lap_times_s": [4.0],
                         "timed_laps": [{"time_s": 4.0, "end_s": 4.0}]}],
            "events": []
        }))
        .unwrap();
        let id = f.app.roster().db().save_result("run", &result).unwrap().0;
        let url = format!(
            "ws://{}/ws?display=tv&replay={id}&speed=4&paused=true",
            f.addr
        );
        let (mut client, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        wait_for(&mut client, "status").await;
        let replay = wait_for(&mut client, "replay").await;
        assert_eq!(replay["replay"]["scope"], "own");
        assert_eq!(replay["replay"]["result"], id);
        assert_eq!(replay["replay"]["speed"], 4);
        assert_eq!(replay["replay"]["paused"], true);
        // It steers its own replay; nothing else.
        let control = json!({"type": "replay_control", "speed": 2, "at_ms": 0}).to_string();
        client.send(WsMessage::text(control)).await.unwrap();
        let replay = wait_for(&mut client, "replay").await;
        assert_eq!(replay["replay"]["speed"], 2);
        client
            .send(WsMessage::text(r#"{"type":"start"}"#))
            .await
            .unwrap();
        assert_eq!(wait_for(&mut client, "error").await["code"], "not_allowed");
        assert_eq!(f.state(), "setup");

        let url = format!("ws://{}/ws?replay=999", f.addr);
        let (mut client, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        assert_eq!(
            wait_for(&mut client, "error").await["code"],
            "unknown_result"
        );
    }

    #[tokio::test]
    async fn every_page_hears_of_a_new_theme_choice_with_a_new_revision() {
        let f = fixture().await;
        let url = format!("ws://{}/ws?display=tv", f.addr);
        let (mut client, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        let first = wait_for(&mut client, "status").await["appearance"].clone();
        assert_eq!(first["display"], Value::Null);
        assert_eq!(first["interface"], Value::Null);
        assert!(first["revision"].is_u64());
        let chosen = slotpilot_store::Appearance {
            display: Some("slotpilot-neon".into()),
            interface: None,
        };
        f.app
            .set_appearance(chosen, |_| Ok::<(), slotpilot_store::DbError>(()))
            .unwrap();
        let next = wait_for(&mut client, "status").await["appearance"].clone();
        assert_eq!(next["display"], "slotpilot-neon");
        assert_eq!(next["interface"], Value::Null);
        assert_ne!(next["revision"], first["revision"]);
    }

    #[tokio::test]
    async fn a_display_replays_the_sample_race_as_result_zero() {
        let f = fixture().await;
        let scene = crate::sample::scenes()[1];
        let url = format!(
            "ws://{}/ws?display=preview&replay=0&at_ms={}&paused=true",
            f.addr, scene.at_ms
        );
        let (mut client, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        wait_for(&mut client, "status").await;
        let replay = wait_for(&mut client, "replay").await;
        assert_eq!(replay["replay"]["scope"], "own");
        assert_eq!(replay["replay"]["result"], 0);
        assert_eq!(replay["replay"]["at_ms"], scene.at_ms);
        assert_eq!(replay["replay"]["paused"], true);
        assert_eq!(
            replay["replay"]["snapshot"]["standings"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/ServerMessage"}),
            &replay,
        );
        // Neither race control's replay nor the results know it.
        let start = json!({"type": "replay_start", "result": 0});
        assert_eq!(
            f.app.command(
                serde_json::from_value(start).unwrap(),
                Some(Role::RaceControl)
            ),
            Err(crate::protocol::ErrorCode::UnknownResult)
        );
    }

    #[tokio::test]
    async fn heartbeats_come_while_nothing_happens() {
        let f = fixture_with(quick()).await;
        let mut client = f.connect(&[]).await;
        for _ in 0..3 {
            wait_for(&mut client, "heartbeat").await;
        }
        assert_eq!(f.state(), "setup");
    }

    #[tokio::test]
    async fn a_client_that_answers_pings_stays_and_its_close_is_logged() {
        let (log, _guard) = log().await;
        let f = fixture_with(quick()).await;
        let mut client = f.connect(&[]).await;
        let reads = async { while let Some(Ok(_)) = client.next().await {} };
        // Three times as long as a silent client may stay.
        assert!(
            tokio::time::timeout(quick().patience * 3, reads)
                .await
                .is_err()
        );
        assert!(line(&log, "connected").await.contains("(no name given)"));
        let close = CloseFrame {
            code: CloseCode::Library(4000),
            reason: "no answer\n".into(),
        };
        client.close(Some(close)).await.unwrap();
        let line = line(&log, "disconnected").await;
        assert!(line.contains("live data: 127.0.0.1:"), "{line}");
        assert!(
            line.ends_with(r#"closed by the client, code 4000 "no answer\n""#),
            "{line}"
        );
    }

    #[tokio::test]
    async fn a_message_larger_than_any_command_ends_the_connection() {
        let (log, _guard) = log().await;
        let f = fixture().await;
        let mut client = f.connect(&[]).await;
        // Up to the limit the service reads it, and refuses it.
        let padded = |size: usize| {
            let message = r#"{"type": "nothing"}"#;
            format!("{message}{}", " ".repeat(size - message.len()))
        };
        assert_eq!(
            command(&mut client, &padded(super::MAX_MESSAGE), "running").await,
            Some("bad_message".to_owned())
        );
        // One byte more, and it does not.
        client
            .send(WsMessage::Text(padded(super::MAX_MESSAGE + 1).into()))
            .await
            .unwrap();
        let line = line(&log, "disconnected").await;
        assert!(line.contains("failed"), "{line}");
    }

    #[tokio::test]
    async fn a_client_that_answers_nothing_is_dropped() {
        let (log, _guard) = log().await;
        let f = fixture_with(quick()).await;
        let _mute = mute(&f, "?display=sport%201,2").await;
        let connected = line(&log, "connected").await;
        assert!(connected.ends_with("(sport 1,2) connected"), "{connected}");
        let line = line(&log, "disconnected").await;
        assert!(line.ends_with("no answer for 0.4 s"), "{line}");
    }

    #[tokio::test]
    async fn a_client_that_takes_nothing_is_dropped() {
        let (log, _guard) = log().await;
        // Only the send may end it.
        let f = fixture_with(Timing {
            heartbeat: Duration::from_secs(60),
            ..quick()
        })
        .await;
        let _mute = mute(&f, "").await;
        line(&log, "connected").await;
        // More than fits into the sockets' buffers.
        let app = f.app.clone();
        let flood = async {
            loop {
                for _ in 0..50 {
                    app.tick();
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        let line = tokio::select! {
            line = line(&log, "disconnected") => line,
            _ = flood => unreachable!(),
        };
        assert!(
            line.contains("a message was not taken within 0.4 s"),
            "{line}"
        );
    }

    #[tokio::test]
    async fn a_command_held_up_on_the_way_is_refused() {
        let (log, _guard) = log().await;
        let f = fixture_with(Timing {
            patience: Duration::from_secs(20),
            ..quick()
        })
        .await;
        let late = quick().late * 4;
        let mut display = mute(&f, "?display=control").await;
        let mut program = mute(&f, "").await;
        tokio::time::sleep(late).await;
        display
            .write_all(&frame(r#"{"type":"start"}"#))
            .await
            .unwrap();
        line(&log, "too late").await;
        assert_eq!(f.state(), "setup");
        // A program that does not name itself may answer pings when it
        // likes.
        program
            .write_all(&frame(r#"{"type":"start"}"#))
            .await
            .unwrap();
        wait_for_state(&f, "running").await;
        // Stopping the cars is always safe.
        display
            .write_all(&frame(r#"{"type":"chaos"}"#))
            .await
            .unwrap();
        wait_for_state(&f, "paused").await;
    }

    #[tokio::test]
    async fn displays_are_served_while_a_command_waits_for_the_database() {
        let f = fixture_with(Timing {
            patience: Duration::from_secs(20),
            late: Duration::from_secs(5),
            ..quick()
        })
        .await;
        let mut program = f.connect(&[bearer(&f.bot)]).await;
        let mut display = f.connect(&[]).await;
        wait_for(&mut display, "heartbeat").await;
        // Something else, a backup say, holds the database a while.
        let (held, holding) = tokio::sync::oneshot::channel();
        let app = f.app.clone();
        let holder = std::thread::spawn(move || {
            let _db = app.roster().db();
            held.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(1_000));
        });
        holding.await.unwrap();
        program
            .send(WsMessage::Text(r#"{"type":"start"}"#.into()))
            .await
            .unwrap();
        let waiting = std::time::Instant::now();
        let mut beats = 0;
        while waiting.elapsed() < Duration::from_millis(600) {
            wait_for(&mut display, "heartbeat").await;
            if waiting.elapsed() < Duration::from_millis(600) {
                beats += 1;
            }
        }
        assert!(beats >= 3, "{beats} heartbeats while the command waited");
        holder.join().unwrap();
        wait_for_state(&f, "running").await;
    }

    async fn wait_for_state(f: &Fixture, state: &str) {
        for _ in 0..500 {
            if f.state() == state {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{} instead of {state}", f.state());
    }

    #[test]
    fn names_of_displays_fit_on_a_line_of_the_log() {
        assert_eq!(display_name("sport 1,2").as_deref(), Some("sport 1,2"));
        assert_eq!(display_name(" a\nb\u{1b} ").as_deref(), Some("ab"));
        assert_eq!(display_name("\n "), None);
        let whole = "ü".repeat(128);
        assert_eq!(display_name(&whole), Some(whole));
        assert_eq!(display_name(&"x".repeat(200)).unwrap().len(), 128);
        assert_eq!(MAX_NAME, 128);
    }

    #[test]
    fn long_names_of_displays_that_differ_late_stay_apart() {
        let name = |lanes: &str| format!("{}.lanes {lanes}", "p".repeat(81));
        let first = display_name(&name("1,2,3,4,5,6,7,8,9,10,11,12,13,14"));
        let second = display_name(&name("1,2,3,4,5,6,7,8,9,10,11,12,13,15"));
        assert_ne!(first, second);
    }
}
