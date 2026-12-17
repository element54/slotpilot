//! The tray's texts, in the languages of the browser UI and in its words
//! (`ui/src/lib/i18n/`).

/// Every text in one language.
#[derive(Debug, PartialEq, Eq)]
pub struct Texts {
    pub starting: &'static str,
    pub running: &'static str,
    pub running_busy: &'static str,
    pub restarting: &'static str,
    pub stopping: &'static str,
    pub stopped: &'static str,
    pub external: &'static str,
    /// With `{address}`.
    pub address_in_use: &'static str,
    pub server_missing: &'static str,
    pub cannot_start: &'static str,
    pub crashed: &'static str,
    pub stopped_uncleanly: &'static str,

    pub open: &'static str,
    /// With `{address}`.
    pub lan: &'static str,
    pub lan_none: &'static str,
    pub lan_local_only: &'static str,
    pub logs: &'static str,
    pub data: &'static str,
    pub server_log: &'static str,
    pub controller_log: &'static str,
    pub autostart: &'static str,
    pub restart: &'static str,
    pub start: &'static str,
    pub quit: &'static str,

    pub confirm_restart: &'static str,
    pub confirm_quit: &'static str,
    pub confirm_busy: &'static str,
    pub cancel: &'static str,

    pub address_in_use_hint: &'static str,
    pub server_missing_hint: &'static str,
    pub see_logs: &'static str,
    pub crashed_restarted: &'static str,
    pub hidden: &'static str,
    pub hidden_hint: &'static str,
    pub server_log_failed: &'static str,
    pub controller_log_failed: &'static str,
    /// What to do about either; what went wrong comes before it.
    pub log_failed_hint: &'static str,
    pub logs_not_kept: &'static str,
    pub autostart_failed: &'static str,
    pub autostart_moved_app: &'static str,
}

pub const ENGLISH: Texts = Texts {
    starting: "The service is starting…",
    running: "The service is running",
    running_busy: "The service is running – a run is under way",
    restarting: "The service is restarting…",
    stopping: "The service is stopping…",
    stopped: "The service has stopped",
    external: "The service is running, started outside this menu",
    address_in_use: "Another program uses the address {address}",
    server_missing: "The program slotpilot-server is missing",
    cannot_start: "The service does not start",
    crashed: "The service has crashed",
    stopped_uncleanly: "The service has stopped, but not cleanly",

    open: "Open race control",
    lan: "Address for phones: {address}",
    lan_none: "Address for phones: no network",
    lan_local_only: "Reachable on this computer only",
    logs: "Open log folder",
    data: "Open data folder",
    server_log: "Server log",
    controller_log: "Connector log",
    autostart: "Start at login",
    restart: "Restart",
    start: "Start the service",
    quit: "Quit",

    confirm_restart: "Really restart the service?",
    confirm_quit: "Really quit SlotPilot?",
    confirm_busy: "A run is under way or the start lights count down: it is interrupted and offered for recovery after the next start.",
    cancel: "Cancel",

    address_in_use_hint: "Close that program, or set another address with SLOTPILOT_ADDR, then start the service from the tray menu.",
    server_missing_hint: "It belongs in the same folder as slotpilot-tray. Please install SlotPilot again.",
    see_logs: "The log folder in the tray menu says more.",
    crashed_restarted: "It was started again. Race control can recover an interrupted run.",
    hidden: "SlotPilot is running, but this desktop shows no tray icons",
    hidden_hint: "Race control works in the browser (starting SlotPilot again opens it); an administrator can stop the service there on the page “Service”. On GNOME, the extension “AppIndicator and KStatusNotifierItem Support” shows tray icons.",
    server_log_failed: "The server log cannot be written",
    controller_log_failed: "The connector log cannot be written",
    log_failed_hint: "SlotPilot goes on without it. Once the cause is gone, switch it on again in the tray menu.",
    logs_not_kept: "The choice of logs could not be saved and holds until SlotPilot quits",
    autostart_failed: "The start at login could not be changed",
    autostart_moved_app: "Move SlotPilot to the Applications folder and open it from there first.",
};

pub const GERMAN: Texts = Texts {
    starting: "Der Dienst startet …",
    running: "Der Dienst läuft",
    running_busy: "Der Dienst läuft – ein Lauf ist im Gange",
    restarting: "Der Dienst startet neu …",
    stopping: "Der Dienst wird beendet …",
    stopped: "Der Dienst ist beendet",
    external: "Der Dienst läuft, außerhalb dieses Menüs gestartet",
    address_in_use: "Ein anderes Programm belegt die Adresse {address}",
    server_missing: "Das Programm slotpilot-server fehlt",
    cannot_start: "Der Dienst startet nicht",
    crashed: "Der Dienst ist abgestürzt",
    stopped_uncleanly: "Der Dienst ist beendet, aber nicht sauber",

    open: "Rennleitung öffnen",
    lan: "Adresse fürs Handy: {address}",
    lan_none: "Adresse fürs Handy: kein Netzwerk",
    lan_local_only: "Nur auf diesem Rechner erreichbar",
    logs: "Log-Ordner öffnen",
    data: "Datenordner öffnen",
    server_log: "Server-Log",
    controller_log: "Connector-Log",
    autostart: "Beim Einloggen starten",
    restart: "Neu starten",
    start: "Dienst starten",
    quit: "Beenden",

    confirm_restart: "Dienst wirklich neu starten?",
    confirm_quit: "SlotPilot wirklich beenden?",
    confirm_busy: "Ein Lauf ist im Gange oder die Startampel zählt herunter: Er wird unterbrochen und nach dem nächsten Start zur Wiederaufnahme angeboten.",
    cancel: "Abbrechen",

    address_in_use_hint: "Beende dieses Programm oder stelle mit SLOTPILOT_ADDR eine andere Adresse ein und starte den Dienst dann im Tray-Menü.",
    server_missing_hint: "Es gehört in denselben Ordner wie slotpilot-tray. Bitte installiere SlotPilot neu.",
    see_logs: "Mehr steht im Log-Ordner (im Tray-Menü).",
    crashed_restarted: "Er wurde wieder gestartet. Die Rennleitung kann einen unterbrochenen Lauf wieder aufnehmen.",
    hidden: "SlotPilot läuft, aber dieser Desktop zeigt keine Tray-Symbole",
    hidden_hint: "Die Rennleitung bedienst du im Browser (ein weiterer Start von SlotPilot öffnet sie); dort kann ein Administrator den Dienst auf der Seite „Dienst“ beenden. Unter GNOME zeigt die Erweiterung „AppIndicator and KStatusNotifierItem Support“ Tray-Symbole an.",
    server_log_failed: "Das Server-Log kann nicht geschrieben werden",
    controller_log_failed: "Das Connector-Log kann nicht geschrieben werden",
    log_failed_hint: "SlotPilot läuft ohne dieses Log weiter. Sobald die Ursache behoben ist, schalte es im Tray-Menü wieder ein.",
    logs_not_kept: "Die Auswahl der Logs ließ sich nicht speichern und gilt nur bis zum Beenden von SlotPilot",
    autostart_failed: "Der Start beim Einloggen ließ sich nicht ändern",
    autostart_moved_app: "Verschiebe SlotPilot zuerst in den Ordner „Programme“ und öffne es von dort.",
};

/// The texts for a system language such as `de-DE` or `de_AT.UTF-8`:
/// English where there is no translation, as in the browser.
pub fn texts_for(locale: Option<&str>) -> &'static Texts {
    let language = locale
        .and_then(|locale| locale.split(['-', '_', '.', '@']).next())
        .unwrap_or_default();
    if language.eq_ignore_ascii_case("de") {
        &GERMAN
    } else {
        &ENGLISH
    }
}

/// The texts in the system's language.
pub fn system_texts() -> &'static Texts {
    texts_for(sys_locale::get_locale().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_language_chooses_the_texts() {
        for german in ["de", "de-DE", "de_AT.UTF-8", "DE"] {
            assert_eq!(texts_for(Some(german)), &GERMAN, "{german}");
        }
        for other in [Some("en-US"), Some("fr-FR"), Some("C"), Some(""), None] {
            assert_eq!(texts_for(other), &ENGLISH, "{other:?}");
        }
    }

    #[test]
    fn placeholders_are_in_every_language() {
        for texts in [&ENGLISH, &GERMAN] {
            assert!(texts.lan.contains("{address}"));
            assert!(texts.address_in_use.contains("{address}"));
        }
    }
}
