//! Local SlotPilot service: web server, live data and race control.
//!
//! Serves the UI from `SLOTPILOT_UI_DIR` (default `ui/dist`) and live race
//! data over the WebSocket at `/ws`, on `SLOTPILOT_ADDR` (default
//! `0.0.0.0:8080`, reachable from the local network). Track and race
//! profiles are JSON files in `SLOTPILOT_DATA_DIR` (default: the system's
//! configuration folder, e.g. `~/.config/slotpilot`).

mod app;
mod protocol;
mod session;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use axum::routing::get;
use slotpilot_cc_sim::Simulator;
use slotpilot_store::ProfileDir;
use slotpilot_store::profile::MAX_LANES;
use tokio::sync::broadcast::error::RecvError;
use tower_http::services::ServeDir;

use crate::app::{App, error_json, report_problems};
use crate::session::Session;

const DEFAULT_ADDR: &str = "0.0.0.0:8080";
const DEFAULT_UI_DIR: &str = "ui/dist";
/// How often a running race is sent to the browsers, for the race clock.
const LIVE_INTERVAL: Duration = Duration::from_millis(100);

/// Where the profiles live: `SLOTPILOT_DATA_DIR`, else the system's
/// configuration folder.
fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("SLOTPILOT_DATA_DIR") {
        return dir.into();
    }
    let name = if cfg!(target_os = "linux") {
        "slotpilot"
    } else {
        "SlotPilot"
    };
    dirs::config_dir()
        .expect("no configuration folder found; set SLOTPILOT_DATA_DIR")
        .join(name)
}

fn fail(message: String) -> ! {
    eprintln!("error: {message}");
    std::process::exit(1);
}

#[tokio::main]
async fn main() {
    let addr: SocketAddr = std::env::var("SLOTPILOT_ADDR")
        .unwrap_or_else(|_| DEFAULT_ADDR.to_owned())
        .parse()
        .expect("SLOTPILOT_ADDR is a socket address such as 0.0.0.0:8080");
    let ui_dir = PathBuf::from(
        std::env::var("SLOTPILOT_UI_DIR").unwrap_or_else(|_| DEFAULT_UI_DIR.to_owned()),
    );
    if !ui_dir.join("index.html").is_file() {
        eprintln!(
            "warning: no UI in {} (run `pnpm build` in ui/)",
            ui_dir.display()
        );
    }

    let profile_dir = ProfileDir::new(data_dir());
    if let Err(error) = profile_dir.create_defaults() {
        fail(format!(
            "cannot create profiles in {}: {error}",
            profile_dir.root().display()
        ));
    }
    let profiles = profile_dir.load();
    report_problems(&profiles);
    println!("profiles: {}", profile_dir.root().display());

    // The simulator offers every lane a track can have; the race ignores
    // lanes its track does not have.
    let (sim, connection) = Simulator::new(MAX_LANES);
    let session = Session::new(connection.controller, profiles.tracks, profiles.races)
        .unwrap_or_else(|_| {
            fail(format!(
                "no usable track and race profile in {}",
                profile_dir.root().display()
            ))
        });
    let app = App::new(session, sim, profile_dir);

    // Track events arrive on a blocking channel: read them on their own thread.
    let events_app = app.clone();
    std::thread::spawn(move || {
        for event in connection.events {
            events_app.track_event(event);
        }
    });

    let live_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(LIVE_INTERVAL);
        loop {
            interval.tick().await;
            if live_app.is_live() {
                live_app.publish();
            }
        }
    });

    let router = Router::new()
        .route("/ws", get(websocket))
        .fallback_service(ServeDir::new(ui_dir))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|error| panic!("cannot listen on {addr}: {error}"));
    println!(
        "slotpilot {} listening on http://{addr}",
        env!("CARGO_PKG_VERSION")
    );
    axum::serve(listener, router).await.expect("server runs");
}

async fn websocket(upgrade: WebSocketUpgrade, State(app): State<App>) -> Response {
    upgrade.on_upgrade(move |socket| client(socket, app))
}

/// Serves one browser: sends every snapshot and handles its messages.
async fn client(mut socket: WebSocket, app: App) {
    let mut updates = app.subscribe();
    if socket
        .send(Message::Text(app.snapshot_json().into()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            update = updates.recv() => match update {
                Ok(json) => {
                    if socket.send(Message::Text(json.into())).await.is_err() {
                        break;
                    }
                }
                // Missed snapshots don't matter: the next one is complete.
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    if let Err(code) = app.handle(&text)
                        && socket.send(Message::Text(error_json(code).into())).await.is_err()
                    {
                        break;
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
        }
    }
}
