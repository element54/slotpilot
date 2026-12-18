//! The journal of the run under way: what the session needs to rebuild a
//! run after a crash of the service. A run begins with `Begin`, which holds
//! the profiles and drivers as they were at the start, so that edits made
//! since do not change the run; then every race control command and every
//! event from the track follows, with its time on the race clock (an
//! event's time mapped from its device's clock) and the device that
//! reported it. Replaying them in order gives the same run again, because
//! the race logic depends on nothing else. The database keeps each entry
//! as JSON.

use serde::{Deserialize, Serialize};
use slotpilot_store::{CommandGiver, PenaltySource, ResultEventKind};

use crate::devices::DeviceId;
use crate::protocol::{CorrectionDto, EntrantDto, LaneEntry, PenaltyDto, SessionKind, StartOrder};
use crate::session::Command;

/// How this version reads the rules of a journaled run. Raise it whenever
/// the same race profile would be raced otherwise than before, e.g. because
/// a setting missing in the profile now means something else, and have
/// `Session::restore` keep to the old rules for older journals.
///
/// - 0: every heat of a race in heats starts with full tanks; the race
///   profile does not say so.
/// - 1: the race profile says whether fuel is carried between heats.
/// - 2: a race or mini race ends once every lane with a driver has
///   finished; before, it waited for every lane.
/// - 3: in a qualifying with everyone at once, only the lanes with a driver
///   qualify (every lane if none has one); before, every lane did.
/// - 4: in a race in heats, laps of a heat that were all set by hand come
///   after as many laps driven, in the standings, the seeding of the final
///   and a duel; before, they counted as completed at no time and won.
pub const RULES_VERSION: u32 = 4;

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
        /// The `HEAT_PLAN_VERSION` a race in heats was planned with; 0 in
        /// journals written before it was recorded.
        #[serde(default)]
        heat_plan: u32,
        /// The `RULES_VERSION` the run is raced by; 0 in journals written
        /// before it was recorded.
        #[serde(default)]
        rules_version: u32,
        /// The track record on the track profile when the run began, in ms,
        /// so that a replay finds the laps of the run that beat it; `None`
        /// without a lap saved on the track, and in journals written before
        /// it was recorded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_record_ms: Option<u64>,
        /// In a pursuit race, the start gap of each track lane in ms: how
        /// long after the first green, in running time, it gets its own.
        /// Worked out once from the qualifying when the run began, so that
        /// a replay starts the lanes alike. Empty in any other run and in
        /// journals written before pursuit races.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        start_gaps_ms: Vec<u64>,
    },
    /// A run got this id, for its results, at `utc`; a restart begins a
    /// new run.
    Run { id: String, utc: String },
    /// Race control gave `command` at `at_ms` on the race clock, at `utc`.
    Command {
        command: Command,
        at_ms: u64,
        utc: String,
        /// Who gave it, for the event log; `None` without a login and in
        /// journals written before commands named their giver.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    Pass {
        lane: usize,
        at_ms: u64,
        /// The device that reported it; `None` in journals written
        /// before passes named their device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<DeviceId>,
    },
    Leave {
        lane: usize,
        at_ms: u64,
        /// The device that reported it; `None` in journals written
        /// before passes named their device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<DeviceId>,
    },
    /// A car on `lane` passed timing point `sector`.
    Sector {
        lane: usize,
        sector: usize,
        at_ms: u64,
        /// The device that reported it; `None` in journals written
        /// before passes named their device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<DeviceId>,
    },
    /// A car on `lane` went through its speed trap from `entered_ms` to
    /// `at_ms`.
    SpeedTrap {
        lane: usize,
        entered_ms: u64,
        at_ms: u64,
        /// The device that reported it; `None` in journals written
        /// before passes named their device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<DeviceId>,
    },
    /// The car on `lane` reached its refuel point apart from start/finish.
    RefuelEnter {
        lane: usize,
        at_ms: u64,
        /// The device that reported it; `None` in journals written
        /// before passes named their device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<DeviceId>,
    },
    /// The car on `lane` left its refuel point apart from start/finish.
    RefuelExit {
        lane: usize,
        at_ms: u64,
        /// The device that reported it; `None` in journals written
        /// before passes named their device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<DeviceId>,
    },
    /// The pause just before was made by the chaos button of `lane`, or of
    /// none, on `device`; recorded for the race events of the run.
    Chaos {
        lane: Option<usize>,
        at_ms: u64,
        /// `None` in journals written before entries named their device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<DeviceId>,
    },
    /// The pause just before was made by the lost connection to `device`.
    ConnectionLost {
        at_ms: u64,
        /// `None` in journals written before entries named their device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<DeviceId>,
    },
    /// A penalty was given to standings row `lane` (in heat `heat` of a
    /// race in heats).
    Penalty {
        lane: usize,
        heat: Option<usize>,
        penalty: PenaltyDto,
        name: Option<String>,
        source: PenaltySource,
        at_ms: u64,
        /// Who gave it, for the event log; `None` without a login and in
        /// journals written before commands named their giver.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    /// Race control took penalty `id` (of heat `heat`) back.
    PenaltyRevoked {
        heat: Option<usize>,
        id: usize,
        at_ms: u64,
        /// Who gave it, for the event log; `None` without a login and in
        /// journals written before commands named their giver.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    /// Race control corrected the laps of standings row `lane` (in heat
    /// `heat` of a race in heats).
    Correction {
        lane: usize,
        heat: Option<usize>,
        correction: CorrectionDto,
        at_ms: u64,
        /// Who gave it, for the event log; `None` without a login and in
        /// journals written before commands named their giver.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    /// Race control took correction `id` (of heat `heat`) back.
    CorrectionRevoked {
        heat: Option<usize>,
        id: usize,
        at_ms: u64,
        /// Who gave it, for the event log; `None` without a login and in
        /// journals written before commands named their giver.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    /// Race control handed the team car of `lane` to `driver`.
    DriverChange {
        lane: usize,
        driver: i64,
        at_ms: u64,
        /// Who gave it, for the event log; `None` without a login and in
        /// journals written before commands named their giver.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    /// `kind` was logged for the run's event log on `lane` (from 0) or the
    /// whole race, about `device` if any: what replaying the other entries
    /// does not rebuild, such as the start lights.
    Logged {
        kind: ResultEventKind,
        lane: Option<usize>,
        /// `None` in journals written before entries named their device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<DeviceId>,
        at_ms: u64,
        /// Who gave it, for the event log; `None` without a login and in
        /// journals written before commands named their giver.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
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
    use crate::protocol::DriverRef;

    #[test]
    fn entries_are_written_as_tagged_json() {
        let entry = JournalEntry::Command {
            command: Command::EndRun,
            at_ms: 1_500,
            utc: "2026-12-06T14:00:00Z".into(),
            by: None,
        };
        let json = serde_json::to_string(&entry).unwrap();
        assert_eq!(
            json,
            r#"{"type":"command","command":"end_run","at_ms":1500,"utc":"2026-12-06T14:00:00Z"}"#
        );
        assert_eq!(serde_json::from_str::<JournalEntry>(&json).unwrap(), entry);
    }

    #[test]
    fn a_begin_keeps_the_start_gaps_and_an_old_one_has_none() {
        // As journaled before pursuit races.
        let old = r#"{"type":"begin","kind":"race","track_id":"club","track":"{}","race_id":"laps-10","race":"{}","lanes":[],"entrants":[],"order":"random","draw":[3,1],"qualifying_result":[1,3],"heat_plan":2,"rules_version":4,"track_record_ms":4100}"#;
        let mut entry: JournalEntry = serde_json::from_str(old).unwrap();
        let JournalEntry::Begin { start_gaps_ms, .. } = &mut entry else {
            panic!("a begin");
        };
        assert!(start_gaps_ms.is_empty());
        // Written as before without gaps.
        assert_eq!(serde_json::to_string(&entry).unwrap(), old);
        if let JournalEntry::Begin { start_gaps_ms, .. } = &mut entry {
            *start_gaps_ms = vec![0, 2_500];
        }
        let json = serde_json::to_string(&entry).unwrap();
        assert!(json.ends_with(r#""track_record_ms":4100,"start_gaps_ms":[0,2500]}"#));
        assert_eq!(serde_json::from_str::<JournalEntry>(&json).unwrap(), entry);
    }

    #[test]
    fn commands_name_who_gave_them() {
        let entry = JournalEntry::PenaltyRevoked {
            heat: None,
            id: 2,
            at_ms: 1_500,
            by: Some(CommandGiver {
                name: "Anna".into(),
                token: false,
            }),
        };
        let json = serde_json::to_string(&entry).unwrap();
        assert_eq!(
            json,
            r#"{"type":"penalty_revoked","heat":null,"id":2,"at_ms":1500,"by":{"name":"Anna"}}"#
        );
        assert_eq!(serde_json::from_str::<JournalEntry>(&json).unwrap(), entry);
    }

    #[test]
    fn drivers_journaled_with_one_name_get_a_first_and_a_last_name() {
        let old = |name: &str| {
            serde_json::from_value::<LaneEntry>(serde_json::json!({
                "driver": {"id": 7, "name": name, "short_name": "ABC",
                           "spoken_name": null, "photo": null},
                "car": null,
            }))
            .unwrap()
            .driver
            .unwrap()
        };
        let anna = old("Anna  Lena Berg");
        assert_eq!(anna.name, "Anna Lena Berg");
        assert_eq!(anna.first_name, "Anna Lena");
        assert_eq!(anna.last_name.as_deref(), Some("Berg"));
        assert_eq!(anna.spoken(), "Anna Lena");
        assert_eq!(old("Bert").last_name, None);
        // Journaled by this version, a first name of two words stays one.
        let lena = DriverRef {
            name: "Anna Lena".into(),
            first_name: "Anna Lena".into(),
            last_name: None,
            ..anna
        };
        let json = serde_json::to_string(&lena).unwrap();
        assert_eq!(serde_json::from_str::<DriverRef>(&json).unwrap(), lena);
    }

    #[test]
    fn entries_without_a_device_are_still_read() {
        let lost: JournalEntry =
            serde_json::from_str(r#"{"type":"connection_lost","at_ms":6000}"#).unwrap();
        assert_eq!(
            lost,
            JournalEntry::ConnectionLost {
                at_ms: 6_000,
                device: None
            }
        );
        let logged: JournalEntry = serde_json::from_str(
            r#"{"type":"logged","kind":"connection_restored","lane":null,"at_ms":7000}"#,
        )
        .unwrap();
        assert_eq!(
            logged,
            JournalEntry::Logged {
                kind: ResultEventKind::ConnectionRestored,
                lane: None,
                device: None,
                at_ms: 7_000,
                by: None,
            }
        );
        let chaos: JournalEntry =
            serde_json::from_str(r#"{"type":"chaos","lane":1,"at_ms":8000}"#).unwrap();
        assert_eq!(
            chaos,
            JournalEntry::Chaos {
                lane: Some(1),
                at_ms: 8_000,
                device: None
            }
        );
    }

    #[test]
    fn passes_name_their_device_and_old_ones_are_still_read() {
        let entry = JournalEntry::Sector {
            lane: 1,
            sector: 2,
            at_ms: 4_000,
            device: Some(DeviceId::new("sectors").unwrap()),
        };
        let json = serde_json::to_string(&entry).unwrap();
        assert_eq!(
            json,
            r#"{"type":"sector","lane":1,"sector":2,"at_ms":4000,"device":"sectors"}"#
        );
        assert_eq!(serde_json::from_str::<JournalEntry>(&json).unwrap(), entry);
        let old = [
            r#"{"type":"pass","lane":0,"at_ms":1000}"#,
            r#"{"type":"leave","lane":0,"at_ms":1000}"#,
            r#"{"type":"sector","lane":0,"sector":1,"at_ms":1000}"#,
            r#"{"type":"speed_trap","lane":0,"entered_ms":900,"at_ms":1000}"#,
            r#"{"type":"refuel_enter","lane":0,"at_ms":1000}"#,
            r#"{"type":"refuel_exit","lane":0,"at_ms":1000}"#,
        ];
        let read: Vec<JournalEntry> = old
            .iter()
            .map(|json| serde_json::from_str(json).unwrap())
            .collect();
        assert_eq!(
            read,
            [
                JournalEntry::Pass {
                    lane: 0,
                    at_ms: 1_000,
                    device: None
                },
                JournalEntry::Leave {
                    lane: 0,
                    at_ms: 1_000,
                    device: None
                },
                JournalEntry::Sector {
                    lane: 0,
                    sector: 1,
                    at_ms: 1_000,
                    device: None
                },
                JournalEntry::SpeedTrap {
                    lane: 0,
                    entered_ms: 900,
                    at_ms: 1_000,
                    device: None
                },
                JournalEntry::RefuelEnter {
                    lane: 0,
                    at_ms: 1_000,
                    device: None
                },
                JournalEntry::RefuelExit {
                    lane: 0,
                    at_ms: 1_000,
                    device: None
                },
            ]
        );
        // Written again as they were.
        for (entry, json) in read.iter().zip(old) {
            assert_eq!(serde_json::to_string(entry).unwrap(), json);
        }
    }

    #[test]
    fn entries_name_their_device() {
        let entry = JournalEntry::ConnectionLost {
            at_ms: 6_000,
            device: Some(DeviceId::new("relays").unwrap()),
        };
        let json = serde_json::to_string(&entry).unwrap();
        assert_eq!(
            json,
            r#"{"type":"connection_lost","at_ms":6000,"device":"relays"}"#
        );
        assert_eq!(serde_json::from_str::<JournalEntry>(&json).unwrap(), entry);
    }
}
