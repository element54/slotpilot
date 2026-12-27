//! The tray on Linux: the icon as a StatusNotifierItem over D-Bus (`ksni`),
//! questions with the desktop's own dialog program (`kdialog`, `zenity`) or
//! else a notification with buttons, and messages as notifications. Nothing
//! of it needs a graphics library.

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use ksni::blocking::{Handle, TrayMethods};
use zbus::{Connection, Proxy, Variant, block_on, fdo};

use crate::desktop::{Desktop, Message, Question};
use crate::icon::ICONS;
use crate::machine::Input;
use crate::menu::{Item, Menu};
use crate::runtime::Msg;

/// The name of the icon the packages install, for notifications.
const ICON_NAME: &str = "slotpilot";

struct Tray {
    menu: Menu,
    icons: Vec<ksni::Icon>,
    sender: Sender<Msg>,
}

impl ksni::Tray for Tray {
    // A click shows the menu, as on the other systems.
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "slotpilot".to_owned()
    }

    fn title(&self) -> String {
        "SlotPilot".to_owned()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.menu.tooltip.clone(),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let mut items = Vec::new();
        for group in &self.menu.groups {
            if !items.is_empty() {
                items.push(ksni::MenuItem::Separator);
            }
            for entry in group {
                let item = entry.item;
                let activate = Box::new(move |tray: &mut Tray, _token| tray.clicked(item));
                // An underscore would mark the next letter as a shortcut.
                let label = entry.label.replace('_', "__");
                items.push(match entry.checked {
                    Some(checked) => ksni::menu::CheckmarkItem {
                        label,
                        enabled: entry.enabled,
                        checked,
                        activate,
                        ..Default::default()
                    }
                    .into(),
                    None => ksni::menu::StandardItem {
                        label,
                        enabled: entry.enabled,
                        activate,
                        ..Default::default()
                    }
                    .into(),
                });
            }
        }
        items
    }

    fn tray_available(&self) {
        let _ = self.sender.send(Msg::Icon(true));
    }

    fn tray_unavailable(&self, reason: ksni::Error) -> bool {
        tracing::info!("no tray on this desktop: {reason:?}");
        let _ = self.sender.send(Msg::Icon(false));
        // It may come yet, e.g. with the panel at login.
        true
    }
}

impl Tray {
    fn clicked(&mut self, item: Item) {
        let _ = self.sender.send(Msg::Clicked(item));
    }
}

/// The icons as StatusNotifierItem wants them: ARGB instead of RGBA.
fn argb_icons() -> Vec<ksni::Icon> {
    ICONS
        .iter()
        .map(|icon| ksni::Icon {
            width: icon.size as i32,
            height: icon.size as i32,
            data: icon
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|[r, g, b, a]| [*a, *r, *g, *b])
                .collect(),
        })
        .collect()
}

/// The dialog programs to try in turn, the one of the desktop (as
/// `XDG_CURRENT_DESKTOP` names it) first, with their arguments for
/// `question`. Both end with 0 for yes.
fn dialogs(desktop: &str, question: &Question) -> [(&'static str, Vec<String>); 2] {
    let Question {
        title,
        text,
        yes,
        no,
    } = question;
    let kdialog = [
        "--title",
        "SlotPilot",
        "--warningcontinuecancel",
        &format!("{title}\n\n{text}"),
        "--continue-label",
        yes,
        "--cancel-label",
        no,
    ];
    let zenity = [
        "--question",
        "--title=SlotPilot",
        &format!("--text={title}\n\n{text}"),
        &format!("--ok-label={yes}"),
        &format!("--cancel-label={no}"),
        "--no-markup",
        "--default-cancel",
        "--width=420",
    ];
    let own = |args: [&str; 8]| args.map(str::to_owned).to_vec();
    let mut dialogs = [("kdialog", own(kdialog)), ("zenity", own(zenity))];
    let qt = desktop
        .split(':')
        .any(|name| name.eq_ignore_ascii_case("KDE") || name.eq_ignore_ascii_case("LXQt"));
    if !qt {
        dialogs.swap(0, 1);
    }
    dialogs
}

/// Asks with a dialog program; `None` if there is none.
fn ask_in_dialog(question: &Question) -> Option<bool> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    for (program, args) in dialogs(&desktop, question) {
        let status = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match status {
            Ok(status) => return Some(status.success()),
            Err(error) => tracing::info!("no {program}: {error}"),
        }
    }
    None
}

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";

async fn notifications() -> zbus::Result<Proxy<'static>> {
    Proxy::new(
        &Connection::session().await?,
        NOTIFICATIONS,
        "/org/freedesktop/Notifications",
        NOTIFICATIONS,
    )
    .await
}

/// Shows a notification, with `actions` as pairs of key and label, and
/// returns its number.
async fn notify(proxy: &Proxy<'_>, title: &str, text: &str, actions: &[&str]) -> zbus::Result<u32> {
    let mut hints = HashMap::from([("desktop-entry", Variant::from("slotpilot-tray"))]);
    // One that asks something stays until it is answered.
    let expires: i32 = if actions.is_empty() {
        -1
    } else {
        hints.insert("urgency", Variant::from(2_u8));
        0
    };
    proxy
        .call(
            "Notify",
            &(
                "SlotPilot",
                0_u32,
                ICON_NAME,
                title,
                text,
                actions,
                hints,
                expires,
            ),
        )
        .await
}

/// How long a question in a notification waits for its answer. Then it
/// counts as "no", also one the notification service lost without a word
/// (it restarted, or the shell dropped the notification), so that the tray
/// can ask again.
const ANSWER_WAIT: Duration = Duration::from_secs(120);

/// What the notification service says about a notification, by its number.
#[derive(Debug)]
enum Said {
    Action(u32, String),
    Closed(u32),
}

/// Asks with a notification with buttons. It waits for the answer outside of
/// `block_on`: all threads share its runtime, which a waiting one holds up.
fn ask_in_notification(question: &Question) -> zbus::Result<bool> {
    let proxy = block_on(notifications())?;
    let can: Vec<String> = block_on(proxy.call("GetCapabilities", &()))?;
    if !can.iter().any(|can| can == "actions") {
        return Err(zbus::Error::Unsupported);
    }
    // Listens first, so that no answer is missed.
    let mut signals = block_on(proxy.receive_all_signals())?;
    let (said, heard) = channel();
    // Ends with the next signal after the answer, at the latest the one
    // that the notification closed.
    std::thread::spawn(move || {
        while let Some(signal) = block_on(signals.next()) {
            let header = signal.header();
            let body = signal.body();
            let news = match header.member().map(|member| member.as_str()) {
                Some("ActionInvoked") => body
                    .deserialize::<(u32, String)>()
                    .map(|(of, action)| Said::Action(of, action)),
                Some("NotificationClosed") => body
                    .deserialize::<(u32, u32)>()
                    .map(|(of, _reason)| Said::Closed(of)),
                _ => continue,
            };
            let Ok(news) = news else { continue };
            if said.send(news).is_err() {
                break;
            }
        }
    });
    let actions = ["yes", &question.yes, "no", &question.no];
    let id = block_on(notify(&proxy, &question.title, &question.text, &actions))?;
    match answer_of(&heard, id, ANSWER_WAIT) {
        Some(yes) => Ok(yes),
        None => {
            tracing::info!("“{}” was not answered in time: no", question.title);
            let _: zbus::Result<()> = block_on(proxy.call("CloseNotification", &(id,)));
            Ok(false)
        }
    }
}

/// The answer to the notification `id` among what is `heard`; `None` if
/// none came within `wait`.
fn answer_of(heard: &Receiver<Said>, id: u32, wait: Duration) -> Option<bool> {
    let until = Instant::now() + wait;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match heard.recv_timeout(left) {
            Ok(Said::Action(of, action)) if of == id => return Some(action == "yes"),
            Ok(Said::Closed(of)) if of == id => return Some(false),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => return None,
            Err(RecvTimeoutError::Disconnected) => return Some(false),
        }
    }
}

pub struct LinuxDesktop {
    tray: Option<Handle<Tray>>,
    sender: Sender<Msg>,
    /// Hears when the newest notification is out.
    telling: Option<Receiver<()>>,
}

/// How long the end of the tray waits for a notification to get out.
const TELL_WAIT: Duration = Duration::from_secs(2);

impl LinuxDesktop {
    pub fn new(sender: Sender<Msg>) -> LinuxDesktop {
        LinuxDesktop {
            tray: None,
            sender,
            telling: None,
        }
    }
}

impl Desktop for LinuxDesktop {
    fn show(&mut self, menu: Menu) {
        if let Some(tray) = &self.tray {
            tray.update(|tray| tray.menu = menu);
            return;
        }
        let tray = Tray {
            menu,
            icons: argb_icons(),
            sender: self.sender.clone(),
        };
        // Without a tray now, it waits for one.
        match tray.assume_sni_available(true).spawn() {
            Ok(handle) => self.tray = Some(handle),
            Err(error) => {
                tracing::error!("no tray icon: {error}");
                let _ = self.sender.send(Msg::Icon(false));
            }
        }
    }

    fn ask(&mut self, question: Question, answer: Box<dyn FnOnce(bool) + Send>) {
        std::thread::spawn(move || {
            let yes = ask_in_dialog(&question).unwrap_or_else(|| {
                ask_in_notification(&question).unwrap_or_else(|error| {
                    tracing::error!("cannot ask “{}”: {error}", question.title);
                    false
                })
            });
            answer(yes);
        });
    }

    fn tell(&mut self, message: Message) {
        tracing::warn!("{}: {}", message.title, message.text);
        let (sender, told) = channel();
        self.telling = Some(told);
        // Without a notification service this may take a minute to fail.
        std::thread::spawn(move || {
            let told = block_on(async {
                let proxy = notifications().await?;
                notify(&proxy, &message.title, &message.text, &[]).await
            });
            if let Err(error) = told {
                tracing::error!("cannot show a notification: {error}");
            }
            let _ = sender.send(());
        });
    }

    fn finish(&mut self) {
        if let Some(telling) = self.telling.take() {
            let _ = telling.recv_timeout(TELL_WAIT);
        }
    }
}

/// How often it is looked whether the login session still exists.
const SESSION_EVERY: Duration = Duration::from_secs(5);

/// Ends the tray when the user logs out: a program without a window is not
/// told by every desktop, and a user's services may go on after it.
pub fn quit_at_logout(sender: Sender<Msg>) {
    let Ok(session) = std::env::var("XDG_SESSION_ID") else {
        return;
    };
    let watch = move || {
        let session = block_on(async {
            let connection = Connection::system().await?;
            let manager = Proxy::new(
                &connection,
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
            )
            .await?;
            let path: zbus::OwnedObjectPath = manager.call("GetSession", &(&session,)).await?;
            Proxy::new(
                &connection,
                "org.freedesktop.login1",
                path,
                "org.freedesktop.DBus.Properties",
            )
            .await
        })?;
        let state = async || -> zbus::Result<String> {
            session
                .call("Get", &("org.freedesktop.login1.Session", "State"))
                .await
                .map(|state: zbus::OwnedVariant| String::try_from(state).unwrap_or_default())
        };
        while !has_ended(block_on(state()))? {
            std::thread::sleep(SESSION_EVERY);
        }
        tracing::info!("the user logged out");
        let _ = sender.send(Msg::Input(Input::MustQuit));
        Ok::<(), zbus::Error>(())
    };
    std::thread::spawn(move || keep_watching(watch, WATCH_AGAIN));
}

/// How long after a failure the login session is watched again.
const WATCH_AGAIN: Duration = Duration::from_secs(30);

/// Runs `watch` until it sees the end of the session; after a failure,
/// e.g. the system bus gone for a moment, again after `pause`, so that a
/// later logout is still seen.
fn keep_watching(mut watch: impl FnMut() -> zbus::Result<()>, pause: Duration) {
    let mut told = false;
    while let Err(error) = watch() {
        if told {
            tracing::debug!("cannot watch the login session: {error}");
        } else {
            tracing::info!("cannot watch the login session, trying again: {error}");
            told = true;
        }
        std::thread::sleep(pause);
    }
}

/// Whether a session with this state is over; one logind does not know any
/// more is. Any other error, e.g. while logind restarts, says nothing about
/// the session, and a race must not end for it.
fn has_ended(state: zbus::Result<String>) -> zbus::Result<bool> {
    match state {
        Ok(state) => Ok(state == "closing"),
        Err(zbus::Error::FDO(error)) => Ok(matches!(*error, fdo::Error::UnknownObject(_))),
        Err(zbus::Error::MethodError(..)) => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An error with this name as the answer to a call.
    fn refusal(name: &'static str) -> zbus::Error {
        let call = zbus::Message::method_call("/", "Get").build(&()).unwrap();
        let answer = zbus::Message::error(&call.header(), name)
            .build(&("no",))
            .unwrap();
        answer.into()
    }

    fn question() -> Question {
        Question {
            title: "Really?".into(),
            text: "A run.".into(),
            yes: "Quit".into(),
            no: "Cancel".into(),
        }
    }

    #[test]
    fn the_dialog_of_the_desktop_comes_first() {
        for (desktop, first) in [
            ("KDE", "kdialog"),
            ("LXQt", "kdialog"),
            ("ubuntu:GNOME", "zenity"),
            ("", "zenity"),
        ] {
            assert_eq!(dialogs(desktop, &question())[0].0, first, "{desktop}");
        }
        for (_, args) in dialogs("KDE", &question()) {
            let args = args.join("\n");
            for text in ["Really?", "A run.", "Quit", "Cancel"] {
                assert!(args.contains(text), "{args}");
            }
        }
    }

    #[test]
    fn a_question_in_a_notification_takes_its_own_answer() {
        let wait = Duration::from_secs(5);
        let (said, heard) = channel();
        said.send(Said::Action(6, "yes".into())).unwrap();
        said.send(Said::Closed(6)).unwrap();
        said.send(Said::Action(7, "yes".into())).unwrap();
        assert_eq!(answer_of(&heard, 7, wait), Some(true));
        said.send(Said::Action(7, "no".into())).unwrap();
        assert_eq!(answer_of(&heard, 7, wait), Some(false));
        // Closed without an answer.
        said.send(Said::Closed(7)).unwrap();
        assert_eq!(answer_of(&heard, 7, wait), Some(false));
    }

    #[test]
    fn a_question_in_a_notification_left_unanswered_ends() {
        let (said, heard) = channel();
        said.send(Said::Closed(6)).unwrap();
        assert_eq!(answer_of(&heard, 7, Duration::from_millis(20)), None);
        // Nothing more to hear: no answer will come.
        drop(said);
        assert_eq!(answer_of(&heard, 7, Duration::from_secs(5)), Some(false));
    }

    #[test]
    fn icons_are_argb() {
        let icons = argb_icons();
        assert_eq!(icons.len(), ICONS.len());
        let (argb, rgba) = (&icons[3].data, ICONS[3].rgba);
        assert_eq!(argb.len(), rgba.len());
        let middle = rgba.len() / 2 + 128;
        assert_eq!(argb[middle], rgba[middle + 3]);
        assert_eq!(argb[middle + 1], rgba[middle]);
    }

    #[test]
    fn a_session_ends_when_it_closes() {
        assert!(!has_ended(Ok("active".into())).unwrap());
        assert!(!has_ended(Ok("online".into())).unwrap());
        assert!(has_ended(Ok("closing".into())).unwrap());
        assert!(has_ended(Err(refusal("org.freedesktop.DBus.Error.UnknownObject"))).unwrap());
    }

    #[test]
    fn watching_the_session_goes_on_after_a_failure() {
        let mut calls = 0;
        keep_watching(
            || {
                calls += 1;
                match calls {
                    1 => Err(zbus::Error::InvalidReply),
                    2 => Err(zbus::Error::Unsupported),
                    _ => Ok(()),
                }
            },
            Duration::from_millis(1),
        );
        assert_eq!(calls, 3);
    }

    #[test]
    fn a_session_goes_on_while_logind_restarts() {
        for name in [
            "org.freedesktop.DBus.Error.NoReply",
            "org.freedesktop.DBus.Error.ServiceUnknown",
        ] {
            assert!(!has_ended(Err(refusal(name))).unwrap(), "{name}");
        }
        assert!(has_ended(Err(zbus::Error::InvalidReply)).is_err());
    }
}
