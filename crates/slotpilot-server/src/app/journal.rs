//! The setup choices and the journal of the run under way, kept in the
//! database so that both survive a restart of the service.

use super::*;

/// How often the race clock of a run under way is written to the journal.
const JOURNAL_CLOCK_EVERY: Duration = Duration::from_secs(1);

impl App {
    /// Takes the setup choices kept from the last run of the service.
    pub(super) fn restore_choices(&self) {
        let stored = match self.roster.db().setup_choices() {
            Ok(Some(stored)) => stored,
            Ok(None) => return,
            Err(error) => {
                tracing::error!("cannot read the setup choices: {error}");
                return;
            }
        };
        let choices: SetupChoices = match serde_json::from_str(&stored) {
            Ok(choices) => choices,
            Err(error) => {
                tracing::error!("the setup choices are broken, ignored: {error}");
                return;
            }
        };
        let entrants = match self.roster.entrants(&choices.entrants, true) {
            Ok(entrants) => entrants,
            Err(error) => {
                tracing::error!("cannot read the chosen drivers: {error:?}");
                Vec::new()
            }
        };
        if let Err(error) = self.session().restore_choices(&choices, entrants) {
            tracing::error!("cannot restore the setup choices: {error:?}");
        }
    }

    /// Writes the setup choices if they changed since they were last
    /// written.
    pub(super) fn store_choices(&self, choices: SetupChoices) {
        let mut written = self.choices_written.lock_or_recover();
        if written.as_ref() == Some(&choices) {
            return;
        }
        let json = serde_json::to_string(&choices).expect("choices serialize");
        match self.roster.db().set_setup_choices(&json) {
            Ok(()) => *written = Some(choices),
            Err(error) => tracing::error!("cannot write the setup choices: {error}"),
        }
    }

    /// Reads the journal left behind by the last run of the service: a run
    /// that was under way is offered to race control to continue.
    pub(super) fn find_interrupted_run(&self) {
        let (entries, clock) = {
            let db = self.roster.db();
            (db.journal(), db.journal_clock())
        };
        let (Ok(entries), Ok(clock)) = (entries, clock) else {
            tracing::error!("cannot read the journal of the last run");
            return;
        };
        let parsed: Result<Vec<JournalEntry>, _> = entries
            .iter()
            .map(|entry| serde_json::from_str(entry))
            .collect();
        match parsed {
            Ok(entries) => self.session().offer_recovery(entries, clock),
            Err(error) => {
                tracing::error!("the journal of the last run is broken, ignored: {error}");
                self.store_journal(vec![JournalChange::Clear], None);
            }
        }
        self.publish();
    }

    /// Writes the journal of the run under way: the session's `changes`
    /// and, at most once a second, the race clock (`clock_ms`), so a run
    /// continues from there after a crash; all in one transaction. The
    /// clock is taken with the changes and written after them, so the
    /// clock of a run left never outlives the journal's clearing. Changes
    /// that cannot be written are kept and written first at the next
    /// publish ([`JournalBacklog`]).
    pub(super) fn store_journal(&self, changes: Vec<JournalChange>, clock_ms: Option<u64>) {
        let clock_ms = clock_ms.filter(|_| {
            let mut written = self.clock_written.lock_or_recover();
            let due = written.is_none_or(|at| at.elapsed() >= JOURNAL_CLOCK_EVERY);
            if due {
                *written = Some(Instant::now());
            }
            due
        });
        let mut backlog = self.journal_backlog.lock_or_recover();
        let held = backlog.held();
        let outcome = backlog.write(changes, clock_ms, |writes| {
            self.roster.db().write_journal(writes)
        });
        match outcome {
            Ok(()) if held > 0 => {
                tracing::info!("the journal is written again, with the {held} changes held");
            }
            Ok(()) => {}
            Err(error) => {
                if clock_ms.is_some() {
                    // Tried again with the changes.
                    *self.clock_written.lock_or_recover() = None;
                }
                let now_held = backlog.held();
                // Once as it begins to fail, not at every publish.
                if held == 0 {
                    tracing::error!(
                        "cannot write the journal, {now_held} changes held to write again: {error}"
                    );
                } else {
                    tracing::debug!(
                        "still cannot write the journal, {now_held} changes held: {error}"
                    );
                }
            }
        }
    }
}
