//! The journal of the run under way: what the session needs to rebuild a
//! run after a crash of the service. A run begins with `Begin`, which holds
//! the profiles and drivers as they were at the start, so that edits made
//! since do not change the run; then every race control command and every
//! event from the track follows, with its time on the race clock. Replaying
//! them in order gives the same run again, because the race logic depends
//! on nothing else. The database keeps each entry as JSON.

use serde::{Deserialize, Serialize};
use slotpilot_store::ResultEventKind;

use crate::protocol::{
    CorrectionDto, EntrantDto, LaneEntry, PenaltyDto, PenaltySourceDto, SessionKind, StartOrder,
};
use crate::session::Command;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JournalEntry {
    /// A run begins from setup with these choices.
    Begin {
        kind: SessionKind,
        track_id: String,
        /// The track profile in its file format.
        track: String,
        race_id: String,
        /// The race profile in its file format.
        race: String,
        lanes: Vec<LaneEntry>,
        entrants: Vec<EntrantDto>,
        order: StartOrder,
        draw: Vec<i64>,
        qualifying_result: Option<Vec<i64>>,
    },
    /// A run got this id, for its results, at `utc`; a restart begins a
    /// new run.
    Run {
        id: String,
        utc: String,
    },
    /// Race control gave `command` at `at_ms` on the race clock, at `utc`.
    Command {
        command: Command,
        at_ms: u64,
        utc: String,
    },
    Pass {
        lane: usize,
        at_ms: u64,
    },
    Leave {
        lane: usize,
        at_ms: u64,
    },
    /// A car on `lane` passed timing point `sector`.
    Sector {
        lane: usize,
        sector: usize,
        at_ms: u64,
    },
    /// A car on `lane` went through its speed trap from `entered_ms` to
    /// `at_ms`.
    SpeedTrap {
        lane: usize,
        entered_ms: u64,
        at_ms: u64,
    },
    /// The car on `lane` reached its refuel point apart from start/finish.
    RefuelEnter {
        lane: usize,
        at_ms: u64,
    },
    /// The car on `lane` left its refuel point apart from start/finish.
    RefuelExit {
        lane: usize,
        at_ms: u64,
    },
    /// The pause just before was made by the chaos button of `lane`, or of
    /// none; recorded for the race events of the run.
    Chaos {
        lane: Option<usize>,
        at_ms: u64,
    },
    /// The pause just before was made by a lost connection to the track
    /// controller.
    ConnectionLost {
        at_ms: u64,
    },
    /// A penalty was given to standings row `lane` (in heat `heat` of a
    /// race in heats).
    Penalty {
        lane: usize,
        heat: Option<usize>,
        penalty: PenaltyDto,
        name: Option<String>,
        source: PenaltySourceDto,
        at_ms: u64,
    },
    /// Race control took penalty `id` (of heat `heat`) back.
    PenaltyRevoked {
        heat: Option<usize>,
        id: usize,
        at_ms: u64,
    },
    /// Race control corrected the laps of standings row `lane` (in heat
    /// `heat` of a race in heats).
    Correction {
        lane: usize,
        heat: Option<usize>,
        correction: CorrectionDto,
        at_ms: u64,
    },
    /// Race control took correction `id` (of heat `heat`) back.
    CorrectionRevoked {
        heat: Option<usize>,
        id: usize,
        at_ms: u64,
    },
    /// Race control handed the team car of `lane` to `driver`.
    DriverChange {
        lane: usize,
        driver: i64,
        at_ms: u64,
    },
    /// `kind` was logged for the run's event log on `lane` (from 0) or the
    /// whole race: what replaying the other entries does not rebuild, such
    /// as the start lights.
    Logged {
        kind: ResultEventKind,
        lane: Option<usize>,
        at_ms: u64,
    },
}

/// A change to the journal that the session asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum JournalChange {
    Append(Box<JournalEntry>),
    /// The run is left: empty the journal.
    Clear,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_written_as_tagged_json() {
        let entry = JournalEntry::Command {
            command: Command::EndRun,
            at_ms: 1_500,
            utc: "2026-12-06T14:00:00Z".into(),
        };
        let json = serde_json::to_string(&entry).unwrap();
        assert_eq!(
            json,
            r#"{"type":"command","command":"end_run","at_ms":1500,"utc":"2026-12-06T14:00:00Z"}"#
        );
        assert_eq!(serde_json::from_str::<JournalEntry>(&json).unwrap(), entry);
    }
}
