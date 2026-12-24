//! Sending to the browsers: the status, the snapshot and the race
//! events, and what one browser gets as it connects ([`Feed`]).

use super::*;

/// The messages for one browser, in order: first the status and the
/// snapshot, then every message for all browsers. A browser too slow to
/// take them all misses some; it then gets the current status and snapshot
/// again and goes on with what is sent after them.
pub struct Feed {
    app: App,
    pub(super) updates: broadcast::Receiver<String>,
    pub(super) pending: VecDeque<String>,
    missed: u64,
}

impl Feed {
    /// How many messages the browser has missed so far.
    pub fn missed(&self) -> u64 {
        self.missed
    }

    /// The next message, or `None` once nothing more is sent. Safe to
    /// cancel, e.g. in `select!`: no message is lost while waiting.
    pub async fn next(&mut self) -> Option<String> {
        loop {
            if let Some(message) = self.pending.pop_front() {
                return Some(message);
            }
            match self.updates.recv().await {
                Ok(message) => return Some(message),
                Err(RecvError::Lagged(missed)) => {
                    tracing::debug!("a browser missed {missed} messages");
                    self.missed += missed;
                    // What is still queued is older than what follows:
                    // go on with messages sent from now on.
                    let (updates, current) = self.app.current_state(true);
                    self.updates = updates;
                    self.pending.extend(current);
                }
                Err(RecvError::Closed) => return None,
            }
        }
    }
}

impl App {
    /// The messages for every browser, as JSON.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.updates.subscribe()
    }

    /// What one browser gets: the status and the snapshot, then every
    /// message for all browsers.
    pub fn feed(&self) -> Feed {
        let replaying = self.replay.lock_or_recover().is_some();
        let (updates, pending) = self.current_state(replaying);
        Feed {
            pending: pending.into(),
            updates,
            app: self.clone(),
            missed: 0,
        }
    }

    /// A new subscription to the messages for every browser with the
    /// status, the snapshot and, with `replay`, the replay as they are now:
    /// no publish lies between them, so every message the subscription
    /// brings is newer.
    fn current_state(&self, replay: bool) -> (broadcast::Receiver<String>, Vec<String>) {
        let _turn = self.publishing.lock_or_recover();
        let updates = self.subscribe();
        let mut current = vec![self.status_json(), self.snapshot_json()];
        if replay {
            current.push(self.replay_json());
        }
        (updates, current)
    }

    /// The current snapshot as JSON.
    pub fn snapshot_json(&self) -> String {
        let mut snapshot = self.session().snapshot();
        if let Some(podium) = snapshot.podium.as_mut() {
            podium.series = self.podium_series();
        }
        snapshot.evening = self.evening_dto();
        snapshot.track_record_ms = self.shown_track_record(&snapshot);
        to_json(&ServerMessage::Snapshot(Box::new(snapshot)))
    }

    /// What changes rarely, with the state of the controller connection
    /// and the speech settings.
    fn status(&self) -> Status {
        let links = self.link_statuses();
        let speech = {
            let speech = self.speech.lock_or_recover();
            SpeechDto {
                output: speech.output,
                muted: speech.muted.iter().cloned().collect(),
                short: speech.short.iter().cloned().collect(),
                prepare: speech.prepare,
                voices: speech.voices.clone(),
            }
        };
        let mut status = self.session().status(&links, speech);
        status.backup = *self.backup_notice.lock_or_recover();
        status.lap_log_failing = self.lap_log_failing.load(Ordering::SeqCst);
        status.signups = *self.signup_notice.lock_or_recover();
        status.appearance = self.appearance();
        status.views_revision = self.views_revision();
        status.presets_revision = self.presets_revision();
        status.roster_revision = self.roster_revision();
        status
    }

    /// Reads whether guests may sign up and how many sign-ups wait, and
    /// sends the status if that changed: after every change of the
    /// sign-ups, and now and then, since the desk closes by itself.
    pub fn refresh_signups(&self) {
        let now = slotpilot_store::unix_seconds(std::time::SystemTime::now());
        let (open, pending, codes) = {
            let db = self.roster().db();
            let (open, codes) = match db.signup_desk() {
                Ok(desk) => {
                    let key = desk.open_key(now).map(str::to_owned);
                    (desk.is_open(now), (key, desk.wifi))
                }
                Err(error) => {
                    tracing::error!("cannot read the sign-up desk: {error}");
                    return;
                }
            };
            if let Err(error) = db.forget_decided_signups(now - slotpilot_store::KEEP_DECIDED_S) {
                tracing::warn!("cannot forget old sign-ups: {error}");
            }
            (open, db.pending_signups().unwrap_or_default(), codes)
        };
        let changed = {
            let mut current = self.signup_notice.lock_or_recover();
            let mut seen = self.signup_codes.lock_or_recover();
            let revision = if seen.as_ref() == Some(&codes) {
                current.revision
            } else {
                current.revision.wrapping_add(1)
            };
            *seen = Some(codes);
            let notice = SignupNotice {
                open,
                pending,
                revision,
            };
            let changed = *current != notice;
            *current = notice;
            changed
        };
        if changed {
            self.publish_status();
        }
    }

    /// The current status as JSON.
    pub fn status_json(&self) -> String {
        to_json(&ServerMessage::Status(Box::new(self.status())))
    }

    /// Sends the status to every browser if it changed since it was last
    /// sent.
    pub(super) fn publish_status(&self) {
        // Held while the status is made and sent, so a status made later
        // is never sent before one made earlier.
        let mut sent = self.status_sent.lock_or_recover();
        let status = self.status_json();
        if sent.as_ref() != Some(&status) {
            let _ = self.updates.send(status.clone());
            *sent = Some(status);
        }
    }

    /// Sends the current snapshot to every browser, after the status if
    /// that changed and followed by the race events since the last one, if
    /// any. Writes the session's journal and results first. One publish at
    /// a time, so all of it follows the session's changes in order.
    pub fn publish(&self) {
        let _turn = self.publishing.lock_or_recover();
        let (
            mut snapshot,
            events,
            results,
            laps,
            free,
            journal,
            commands,
            choices,
            devices,
            counting_down,
            waits,
            run,
            clock,
            starts,
            in_run,
        ) = {
            let mut session = self.session();
            // A track chosen or changed in setup may name another controller.
            let track = session.track();
            self.links.want(track);
            (
                session.snapshot(),
                session.take_announcements(),
                session.take_result_changes(),
                session.take_lap_batches(),
                session.take_free_laps(),
                session.take_journal_changes(),
                session.take_commands(),
                session.setup_choices(),
                session.devices().clone(),
                session.counting_down(),
                session.waits_in_setup(),
                session.run_id(),
                session.journal_clock(),
                session.starts_begun(),
                session.lanes_in_run(),
            )
        };
        if !waits {
            self.end_lamp_tests();
        }
        let power = self.wanted_power(&snapshot, waits);
        self.switch_power(&devices, power);
        // Before the drive, so a timer reset goes out before the start key.
        self.switch_control_unit(starts, in_run);
        self.switch_drive(&devices, wanted_drive(&snapshot, counting_down));
        self.switch_lights();
        self.store_journal(journal, clock);
        let series_choice = choices.series;
        self.store_choices(choices);
        self.keep_laps(&results, laps, free);
        let results = self.missing_results(results);
        let followed = self.follow_evening(run.as_deref(), snapshot.kind, &results);
        let mut next_choice = self.store_results(results, series_choice, &followed.runs);
        if followed.done
            && let Some(choice) = self.assign_evening_series()
        {
            next_choice = Some(choice);
        }
        if let Some(choice) = next_choice {
            // The round chosen has its race: the next goes to the next.
            let choices = {
                let mut session = self.session();
                session.set_series_choice(choice);
                session.setup_choices()
            };
            snapshot.series_choice = choice;
            self.store_choices(choices);
        }
        if let Some(podium) = snapshot.podium.as_mut() {
            podium.series = self.podium_series();
        }
        if self.apply_evening_section() {
            // The next section is set up: the snapshot shows it.
            let choices = {
                let session = self.session();
                snapshot = session.snapshot();
                session.setup_choices()
            };
            self.store_choices(choices);
        }
        snapshot.evening = self.evening_dto();
        snapshot.track_record_ms = self.shown_track_record(&snapshot);
        self.look_up_track_record();
        self.publish_status();
        let busy = counting_down || !matches!(snapshot.state, RaceStatus::Setup | RaceStatus::Over);
        let _ = self
            .updates
            .send(to_json(&ServerMessage::Snapshot(Box::new(snapshot))));
        if !events.is_empty() {
            let _ = self
                .updates
                .send(to_json(&ServerMessage::Announcements { events }));
        }
        // A run under way, or the start lights, end a replay at once.
        if busy {
            self.end_replay();
        }
        // Last: it holds up nothing the race needs.
        self.log_commands(&commands);
    }

    /// Writes commands that took effect to the log of commands.
    fn log_commands(&self, commands: &[LoggedCommand]) {
        if commands.is_empty() {
            return;
        }
        let db = self.roster.db();
        for command in commands {
            command_log::write(&db, command);
        }
    }

    /// Removes the entries of the log of commands kept longer than
    /// administrators want; called at the start and regularly.
    pub fn expire_command_log(&self) {
        command_log::expire(&self.roster.db());
    }
}

/// An error message for a browser, as JSON.
pub fn error_json(code: ErrorCode) -> String {
    to_json(&ServerMessage::Error { code })
}

/// The heartbeat, as JSON.
pub fn heartbeat_json() -> String {
    to_json(&ServerMessage::Heartbeat)
}

pub(crate) fn to_json(message: &ServerMessage) -> String {
    // Serializing these plain data types cannot fail.
    serde_json::to_string(message).expect("server message serializes")
}
