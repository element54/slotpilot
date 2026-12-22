//! What goes into the log of race control's commands
//! (`slotpilot_store::LoggedCommand`): the session describes the commands
//! that took effect on its run ([`crate::session::Session::given_by`]),
//! this module those on saved results. Writing the log never keeps a
//! command from taking effect: a failure is only logged.

use std::time::{SystemTime, UNIX_EPOCH};

use slotpilot_store::{
    CommandAction, CommandGiver, CommandPenalty, CommandRun, Database, LoggedCommand, RaceResult,
    ResultCorrectionKind, SavedResult,
};

/// Whoever gives the command the session is applying.
#[derive(Debug, Clone)]
pub struct Acting {
    /// `None` without a login (chaos).
    pub by: Option<CommandGiver>,
    /// What the command turned out to be about.
    pub concern: Concern,
}

/// What a command is about within its run.
#[derive(Debug, Clone, Default)]
pub struct Concern {
    /// The heat of a race in heats, by index.
    pub heat: Option<usize>,
    /// Counting from 1.
    pub lane: Option<usize>,
    pub driver: Option<String>,
    pub team: Option<String>,
    pub penalty: Option<CommandPenalty>,
    pub correction: Option<ResultCorrectionKind>,
    /// For a start given although not every lane was ready: those lanes,
    /// counting from 1.
    pub not_ready: Vec<usize>,
}

/// The entry for `action` by `by` on `run` (its heat the one of `concern`,
/// if that names one).
pub fn command(
    action: CommandAction,
    by: Option<CommandGiver>,
    run: CommandRun,
    concern: Concern,
) -> LoggedCommand {
    LoggedCommand {
        by,
        action,
        run: CommandRun {
            heat: concern.heat.map(|index| index + 1).or(run.heat),
            ..run
        },
        lane: concern.lane,
        driver: concern.driver,
        team: concern.team,
        penalty: concern.penalty,
        correction: concern.correction,
        button: None,
        not_ready: concern.not_ready,
    }
}

/// What was done to a saved result.
#[derive(Debug, Clone, Copy)]
pub enum ResultChange {
    /// Penalty `id` was given or taken back.
    Penalty {
        id: usize,
        revoked: bool,
    },
    /// Correction `id` was made or taken back.
    Correction {
        id: usize,
        revoked: bool,
    },
    Deleted,
}

/// The entry for `change` by `by` on the saved result `saved`, as it is
/// after the change (or was before it was deleted).
pub fn on_result(
    saved: &SavedResult,
    change: ResultChange,
    by: Option<CommandGiver>,
) -> LoggedCommand {
    let result = &saved.result;
    let (action, concern) = match change {
        ResultChange::Penalty { id, revoked } => {
            let penalty = result.penalties.iter().find(|penalty| penalty.id == id);
            let action = if revoked {
                CommandAction::RevokePenalty
            } else {
                CommandAction::GivePenalty
            };
            let concern = penalty.map(|penalty| Concern {
                penalty: Some(CommandPenalty {
                    penalty: penalty.penalty,
                    name: penalty.name.clone(),
                }),
                ..entry_concern(result, penalty.lane, penalty.driver.as_ref().map(|d| d.id))
            });
            (action, concern)
        }
        ResultChange::Correction { id, revoked } => {
            let correction = result.corrections.iter().find(|c| c.id == id);
            let action = if revoked {
                CommandAction::RevokeCorrection
            } else {
                CommandAction::Correct
            };
            let concern = correction.map(|correction| Concern {
                correction: Some(correction.correction),
                ..entry_concern(
                    result,
                    correction.lane,
                    correction.driver.as_ref().map(|d| d.id),
                )
            });
            (action, concern)
        }
        ResultChange::Deleted => (CommandAction::DeleteResult, None),
    };
    let run = CommandRun {
        id: Some(saved.run.clone()),
        result: Some(saved.id.0),
        kind: result.kind,
        mini: result.mini,
        heat: result.heat.map(|heat| heat.number),
        started_at: Some(result.started_at.clone()),
        track: result.track.name.clone(),
        race_profile: result.race_profile.name.clone(),
        name: None,
    };
    command(action, by, run, concern.unwrap_or_default())
}

/// Who the entry of `result` on `lane` with driver `driver` is: the team,
/// if one drove, else the driver.
fn entry_concern(result: &RaceResult, lane: Option<usize>, driver: Option<i64>) -> Concern {
    let entry = result
        .entries
        .iter()
        .find(|entry| entry.lane == lane && entry.driver.as_ref().map(|d| d.id) == driver);
    let team = entry.and_then(|entry| entry.team.as_ref().map(|team| team.name.clone()));
    Concern {
        lane,
        driver: entry
            .filter(|_| team.is_none())
            .and_then(|entry| entry.driver.as_ref().map(|driver| driver.name.clone())),
        team,
        ..Concern::default()
    }
}

/// Now, in Unix seconds.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// Writes `command`, given now, to the log.
pub fn write(db: &Database, command: &LoggedCommand) {
    if let Err(error) = db.log_command(now(), command) {
        tracing::error!("cannot write the log of commands: {error}");
    }
}

/// Removes the entries kept longer than administrators want.
pub fn expire(db: &Database) {
    match db.expire_command_log(now()) {
        Ok(0) => {}
        Ok(count) => tracing::info!("{count} expired entries of the command log removed"),
        Err(error) => tracing::error!("cannot clear the log of commands: {error}"),
    }
}
