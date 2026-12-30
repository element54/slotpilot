//! The log of race control's commands: who started, paused, ended or threw
//! away a run, gave or took back penalties and corrections, and deleted
//! results, and when. It is kept apart from the results, so its entries
//! outlive a run thrown away and a result deleted, and names givers as
//! text, so they outlive a user deleted. Entries go only by age, after the
//! time administrators set ([`Database::command_log_days`]), never one by
//! one.

use std::collections::HashMap;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::{Database, DbError};
use crate::result_corrections::ResultCorrectionKind;
use crate::results::{ResultKind, ResultPenaltyKind};

/// Who gave a command: a user, or a program with an API token, by the name
/// it had then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct CommandGiver {
    /// The name of the user, or of the API token.
    pub name: String,
    /// The command came with an API token, whose name it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "openapi", schema(default = false))]
    pub token: bool,
}

/// What was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CommandAction {
    /// A run, heat or qualifying run was started; with start lights, their
    /// countdown.
    Start,
    Pause,
    /// Chaos was called in a race view or by a program, which pauses.
    Chaos,
    Resume,
    /// The run was ended; its result stands.
    End,
    /// The heat or qualifying run was ended early.
    EndRun,
    /// The heat was thrown away, to be driven again.
    DiscardHeat,
    /// The run was thrown away.
    Discard,
    /// The run was begun from scratch.
    Restart,
    /// A run interrupted by a crash was continued.
    RecoverRun,
    /// A run interrupted by a crash was thrown away.
    DiscardRecovery,
    /// A team's car was handed to another driver.
    ChangeDriver,
    /// A driver was put on a lane during practice, or moved to another.
    PutOnLane,
    /// A driver was taken off a lane during practice, which nobody has now.
    TakeOffLane,
    /// Race control called rain or dry weather.
    Weather,
    GivePenalty,
    RevokePenalty,
    Correct,
    RevokeCorrection,
    /// Race control entered the metre laps of a race or heat whose time
    /// ran out.
    EnterMetreLaps,
    /// Race control noted or corrected where the cars stood after a heat.
    NotePositions,
    /// A saved result was deleted.
    DeleteResult,
    /// Race control marked a lane ready to start, as its ready button
    /// would.
    MarkReady,
    /// Race control marked a lane as not ready (waiting) again.
    MarkWaiting,
}

/// The run or saved result a command was about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CommandRun {
    /// The run's id, which its results carry; `null` while the start
    /// lights count down to it.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub id: Option<String>,
    /// The saved result, for what was done to one; it may be deleted
    /// since.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub result: Option<i64>,
    pub kind: ResultKind,
    /// A mini race, set up without a race profile.
    pub mini: bool,
    /// The heat of a race in heats, counting from 1, if it was about one.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub heat: Option<usize>,
    /// When the run began, in UTC (RFC 3339).
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub started_at: Option<String>,
    /// The track profile's name; empty if it has none.
    pub track: String,
    /// The race profile's name; empty for a mini race.
    pub race_profile: String,
    /// The name race control gave the run, as it is now (read from the
    /// names of runs, not kept with the command).
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub name: Option<String>,
}

/// A penalty given or taken back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CommandPenalty {
    pub penalty: ResultPenaltyKind,
    /// What it was for, e.g. the name of the catalog entry.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub name: Option<String>,
}

/// Why a start button at the track started or resumed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum StartRefusal {
    /// A device the run needs is missing or still matching its clock.
    NotConnected,
    /// A device's firmware is being updated.
    UpdateRunning,
    /// Data of another race program or the package of a series is being
    /// imported, or an import taken back.
    ImportRunning,
    /// A chaos switch is on.
    ChaosSwitchOn,
    /// The race in heats has no entrants.
    NoEntrants,
    /// Someone of the field has no lane, and the run would leave them out.
    DriversWithoutLane,
    /// A run interrupted by a crash waits to be continued or thrown away
    /// by race control.
    RecoveryOffered,
    /// The run is over: race control goes back to setup or restarts.
    RunOver,
    /// What is set up cannot start.
    NotAllowed,
    /// The race profile starts only once every lane with a driver is
    /// ready, and some are not.
    NotReady,
}

/// The start button at the track that gave a command, or whose press was
/// refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct CommandButton {
    /// The name its device had then.
    pub device: String,
    /// Its input on that device, counting from 1; `null` for a press the
    /// simulator played without a start button of its own in the track
    /// profile.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub input: Option<u8>,
    /// Why the press started nothing; `null` if it did.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub refused: Option<StartRefusal>,
}

/// A command that took effect, or a start button's press that was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LoggedCommand {
    /// Who gave it; `null` for a command without a login (chaos, a start
    /// button).
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub by: Option<CommandGiver>,
    /// The start button at the track that gave it (`by` is then `null`),
    /// or whose press was refused (`refused` says why; the action is what
    /// it would have done). Entries written before start buttons have
    /// none.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub button: Option<CommandButton>,
    pub action: CommandAction,
    pub run: CommandRun,
    /// The lane it was about, counting from 1.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub lane: Option<usize>,
    /// The name of the driver it was about; for a driver change the one
    /// who took over.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub driver: Option<String>,
    /// The name of the team it was about, if a team drove.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub team: Option<String>,
    /// The penalty given or taken back.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub penalty: Option<CommandPenalty>,
    /// The correction made or taken back.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub correction: Option<ResultCorrectionKind>,
    /// For a start that race control gave although the race profile
    /// starts only once every lane is ready: the lanes not ready then,
    /// counting from 1. Left out (empty) otherwise, and in entries written
    /// before ready buttons.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "openapi", schema(required = false))]
    pub not_ready: Vec<usize>,
}

/// An entry of the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CommandLogEntry {
    /// Higher for every later entry.
    pub id: i64,
    /// When, in Unix seconds.
    pub at: i64,
    pub command: LoggedCommand,
}

/// Some entries of the log, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CommandLogPage {
    pub entries: Vec<CommandLogEntry>,
    /// What to give as `before` for the next older entries; `null` when
    /// there are none.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub older: Option<i64>,
}

const DAY_S: i64 = 24 * 60 * 60;

impl Database {
    /// Adds `command`, given at `at` (Unix seconds), to the log.
    pub fn log_command(&self, at: i64, command: &LoggedCommand) -> Result<i64, DbError> {
        let document = serde_json::to_string(command).expect("a command serializes");
        self.conn().execute(
            "INSERT INTO command_log (at, command) VALUES (?1, ?2)",
            params![at, document],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// At most `limit` entries, newest first: the latest, or those before
    /// entry `before`. An entry that cannot be read is left out.
    pub fn command_log(
        &self,
        before: Option<i64>,
        limit: usize,
    ) -> Result<CommandLogPage, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT id, at, command FROM command_log WHERE id < ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let before = before.unwrap_or(i64::MAX);
        // One more than wanted tells whether older ones follow.
        let wanted = i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1);
        let mut rows = statement
            .query_map(params![before, wanted], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<Result<Vec<(i64, i64, String)>, _>>()?;
        let more = rows.len() > limit;
        rows.truncate(limit);
        let older = more.then(|| rows.last().map(|row| row.0)).flatten();
        let mut names: HashMap<String, Option<String>> = HashMap::new();
        let mut entries = Vec::new();
        for (id, at, document) in rows {
            let Ok(mut command) = serde_json::from_str::<LoggedCommand>(&document) else {
                continue;
            };
            command.run.name = match &command.run.id {
                Some(run) => match names.get(run) {
                    Some(name) => name.clone(),
                    None => {
                        let name = self.run_name(run)?;
                        names.insert(run.clone(), name.clone());
                        name
                    }
                },
                None => None,
            };
            entries.push(CommandLogEntry { id, at, command });
        }
        Ok(CommandLogPage { entries, older })
    }

    /// Removes the entries older at `now` (Unix seconds) than the log is
    /// kept; returns how many.
    pub fn expire_command_log(&self, now: i64) -> Result<usize, DbError> {
        let Some(days) = self.command_log_days()? else {
            return Ok(0);
        };
        Ok(self.conn().execute(
            "DELETE FROM command_log WHERE at < ?1",
            [now - i64::from(days) * DAY_S],
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(action: CommandAction) -> LoggedCommand {
        LoggedCommand {
            by: Some(CommandGiver {
                name: "Anna".to_owned(),
                token: false,
            }),
            action,
            run: CommandRun {
                id: Some("run-1".to_owned()),
                result: None,
                kind: ResultKind::Race,
                mini: false,
                heat: None,
                started_at: Some("2026-12-06T14:00:00Z".to_owned()),
                track: "Home".to_owned(),
                race_profile: "2 laps".to_owned(),
                name: None,
            },
            lane: None,
            driver: None,
            team: None,
            penalty: None,
            correction: None,
            button: None,
            not_ready: Vec::new(),
        }
    }

    fn actions(page: &CommandLogPage) -> Vec<CommandAction> {
        page.entries
            .iter()
            .map(|entry| entry.command.action)
            .collect()
    }

    #[test]
    fn commands_are_kept_as_given_and_read_newest_first_in_pages() {
        use CommandAction::*;
        let db = Database::open_in_memory().unwrap();
        assert!(db.command_log(None, 10).unwrap().entries.is_empty());
        let penalty = LoggedCommand {
            lane: Some(2),
            driver: Some("Bea".to_owned()),
            penalty: Some(CommandPenalty {
                penalty: ResultPenaltyKind::Time { time_ms: 5_000 },
                name: Some("Cutting".to_owned()),
            }),
            ..command(GivePenalty)
        };
        db.log_command(100, &command(Start)).unwrap();
        let id = db.log_command(101, &penalty).unwrap();
        db.log_command(102, &command(End)).unwrap();
        let page = db.command_log(None, 2).unwrap();
        assert_eq!(actions(&page), [End, GivePenalty]);
        assert_eq!((page.entries[1].id, page.entries[1].at), (id, 101));
        assert_eq!(page.entries[1].command, penalty);
        assert_eq!(page.older, Some(id));
        let rest = db.command_log(page.older, 2).unwrap();
        assert_eq!((actions(&rest), rest.older), (vec![Start], None));
    }

    #[test]
    fn a_command_carries_the_name_its_run_has_now() {
        let db = Database::open_in_memory().unwrap();
        db.log_command(100, &command(CommandAction::Start)).unwrap();
        let countdown = LoggedCommand {
            run: CommandRun {
                id: None,
                ..command(CommandAction::Start).run
            },
            ..command(CommandAction::Start)
        };
        db.log_command(101, &countdown).unwrap();
        let name_of = |index: usize| {
            db.command_log(None, 10).unwrap().entries[index]
                .command
                .run
                .name
                .clone()
        };
        assert_eq!(name_of(1), None);
        db.set_run_name("run-1", Some("Club race")).unwrap();
        assert_eq!(name_of(1).as_deref(), Some("Club race"));
        assert_eq!(name_of(0), None);
    }

    #[test]
    fn a_start_button_is_kept_with_its_command_and_old_entries_have_none() {
        let db = Database::open_in_memory().unwrap();
        let pressed = LoggedCommand {
            by: None,
            button: Some(CommandButton {
                device: "Main".to_owned(),
                input: Some(9),
                refused: None,
            }),
            ..command(CommandAction::Start)
        };
        let refused = LoggedCommand {
            button: Some(CommandButton {
                refused: Some(StartRefusal::NotConnected),
                ..pressed.button.clone().unwrap()
            }),
            ..pressed.clone()
        };
        db.log_command(1, &pressed).unwrap();
        db.log_command(2, &refused).unwrap();
        // As written before there were start buttons.
        let mut old = serde_json::to_value(command(CommandAction::End)).unwrap();
        old.as_object_mut().unwrap().remove("button");
        db.conn()
            .execute(
                "INSERT INTO command_log (at, command) VALUES (3, ?1)",
                [old.to_string()],
            )
            .unwrap();
        let page = db.command_log(None, 10).unwrap();
        let commands: Vec<&LoggedCommand> =
            page.entries.iter().map(|entry| &entry.command).collect();
        assert_eq!(commands, [&command(CommandAction::End), &refused, &pressed]);
        let written = serde_json::to_value(&refused).unwrap();
        assert_eq!(written["button"]["refused"], "not_connected");
    }

    #[test]
    fn a_start_without_everyone_ready_keeps_the_lanes_not_ready() {
        let db = Database::open_in_memory().unwrap();
        let anyway = LoggedCommand {
            not_ready: vec![2, 3],
            ..command(CommandAction::Start)
        };
        let marked = LoggedCommand {
            lane: Some(1),
            ..command(CommandAction::MarkReady)
        };
        db.log_command(1, &anyway).unwrap();
        db.log_command(2, &marked).unwrap();
        let page = db.command_log(None, 10).unwrap();
        assert_eq!(page.entries[1].command, anyway);
        assert_eq!(page.entries[0].command, marked);
        let written = serde_json::to_value(&anyway).unwrap();
        assert_eq!(written["not_ready"], serde_json::json!([2, 3]));
        assert_eq!(
            serde_json::to_value(&marked).unwrap()["action"],
            "mark_ready"
        );
        // Left out when every lane was ready, and as old entries have it.
        let plain = serde_json::to_value(command(CommandAction::Start)).unwrap();
        assert!(plain.get("not_ready").is_none());
        assert_eq!(
            serde_json::from_value::<LoggedCommand>(plain).unwrap(),
            command(CommandAction::Start)
        );
        assert_eq!(
            serde_json::to_value(StartRefusal::NotReady).unwrap(),
            "not_ready"
        );
    }

    #[test]
    fn an_entry_that_cannot_be_read_is_left_out() {
        use CommandAction::*;
        let db = Database::open_in_memory().unwrap();
        db.log_command(1, &command(Start)).unwrap();
        db.conn()
            .execute("INSERT INTO command_log (at, command) VALUES (2, '{}')", [])
            .unwrap();
        db.log_command(3, &command(End)).unwrap();
        let page = db.command_log(None, 2).unwrap();
        assert_eq!(actions(&page), [End]);
        let rest = db.command_log(page.older, 2).unwrap();
        assert_eq!((actions(&rest), rest.older), (vec![Start], None));
    }

    #[test]
    fn entries_stay_forever_unless_a_time_is_set() {
        use CommandAction::*;
        let mut db = Database::open_in_memory().unwrap();
        db.log_command(0, &command(Start)).unwrap();
        db.log_command(5 * DAY_S, &command(End)).unwrap();
        let now = 34 * DAY_S;
        assert_eq!(db.expire_command_log(now).unwrap(), 0);
        db.set_command_log_days(Some(30)).unwrap();
        assert_eq!(db.expire_command_log(now).unwrap(), 1);
        assert_eq!(actions(&db.command_log(None, 10).unwrap()), [End]);
        db.set_command_log_days(None).unwrap();
        assert_eq!(db.expire_command_log(i64::MAX).unwrap(), 0);
    }

    #[test]
    fn a_giver_says_only_of_a_token_that_it_is_one() {
        let user = CommandGiver {
            name: "Anna".to_owned(),
            token: false,
        };
        let token = CommandGiver {
            name: "Overlay".to_owned(),
            token: true,
        };
        let json = |giver| serde_json::to_string(giver).unwrap();
        assert_eq!(json(&user), r#"{"name":"Anna"}"#);
        assert_eq!(json(&token), r#"{"name":"Overlay","token":true}"#);
        assert_eq!(
            serde_json::from_str::<CommandGiver>(&json(&user)).unwrap(),
            user
        );
    }
}
