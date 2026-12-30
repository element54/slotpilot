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
use slotpilot_store::{CommandGiver, JournalWrite, PenaltySource, ResultEventKind};

use crate::devices::DeviceId;
use crate::protocol::{
    CorrectionDto, DriverMetreLapDto, EntrantDto, LaneEntry, PenaltyDto, SessionKind, StartOrder,
};
use crate::session::Command;

/// How this version reads the rules of a journaled run. Raise it whenever
/// the same race profile would be raced otherwise than before, e.g. because
/// a setting missing in the profile now means something else, and have
/// `Session::restore` keep to the old rules for older journals, down to
/// [`OLDEST_RULES_VERSION`].
///
/// - 4 (0.1.0): in a race in heats, laps of a heat that were all set by
///   hand come after as many laps driven, in the standings, the seeding of
///   the final and a duel. Versions 0 to 3 were raced by versions before
///   0.1.0 only.
/// - 5: on the same laps, a lane with laps added by hand comes after the
///   lanes that drove theirs, also when it completed laps of its own, in
///   a race, a race in heats and a duel; before, the laps added counted as
///   completed at its last pass.
/// - 6: a car on a lane without a driver is placed after the lanes with
///   one, so it never leads nor, with the finish after the leader,
///   finishes the others; before, it was placed by its laps.
/// - 7: with rain and without tire wear every lane has a tire type, which
///   is changed and costs the penalty for the wrong type; before, rain
///   alone was only weather, without tires.
/// - 8: tires without wear are changed only while they are the wrong type
///   for the weather, and rain that begins or ends in a stand starts the
///   change time; before, every long enough stand changed them, once.
/// - 9: in a race ending with the metre lap, a car rolling over
///   start/finish up to 3 s after the time ran out completes a lap;
///   before, no pass after it counted.
/// - 10: in a race in heats ending with the metre lap, a car goes on where
///   it stopped in its driver's last heat, only the metre lap after a
///   driver's last heat counts, and a heat in which nobody owes one ends
///   by itself; before, every heat began at the line and waited for its
///   metre laps, which were added up.
/// - 11: rain at random is drawn by average times, a length for each phase;
///   before, on a grid of the race clock with a chance of rain at each
///   slot.
/// - 12: a heat ending with the metre lap that race control ends early waits
///   for the metre laps its drivers owe, as after its time; before, it was
///   over at once without them.
pub const RULES_VERSION: u32 = 12;

/// The oldest `RULES_VERSION` whose runs are continued, that of 0.1.0: the
/// journal of an older version is cleared instead.
pub const OLDEST_RULES_VERSION: u32 = 4;

/// How a run on a Carrera Control Unit keeps its fuel, fixed when it
/// begins, so that a switch changed during the run changes nothing of it
/// and a replay of its journal does the same.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlUnitRun {
    /// The fuel comes from the Control Unit (its switch on ON or REAL), and
    /// the race profile's fuel is off for the run; else the race profile's.
    pub fuel: bool,
    /// The Control Unit's pit lane adapter is connected: the cars stop and
    /// refuel in its pit lane, which counts their pit stops.
    pub pit_lane: bool,
}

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
        /// The field; in journals written up to 0.3.0 (without `places`)
        /// only who drives in a race in heats.
        entrants: Vec<EntrantDto>,
        /// The lane of each of `entrants`, if they have one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        places: Option<Vec<Option<usize>>>,
        order: StartOrder,
        draw: Vec<i64>,
        qualifying_result: Option<Vec<i64>>,
        /// The `HEAT_PLAN_VERSION` a race in heats was planned with; 0 in
        /// journals written before it was recorded.
        #[serde(default)]
        heat_plan: u32,
        /// The `RULES_VERSION` the run is raced by; 0 in journals written
        /// before it was recorded, by versions before 0.1.0, which are not
        /// continued.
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
        /// On a Carrera Control Unit, where the run's fuel comes from and
        /// where its cars stop, as the Control Unit's switch and pit lane
        /// adapter stood when the run began; `None` on any other track and
        /// in journals written before.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        control_unit: Option<ControlUnitRun>,
        /// In a qualifying whose drivers take turns, in groups or one after
        /// another, because there are more of them than lanes or everyone
        /// drives on every lane: their ids in this order, which with the
        /// race profile gives the runs. `None` in any other run and in
        /// journals written before, whose drivers are those of the lanes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        qualifying_draw: Option<Vec<i64>>,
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
        /// Every lane of a button that several share, `lane` the first of
        /// them; left out for one lane or none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lanes: Vec<usize>,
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
    /// race in heats, or run `heat` of a qualifying by run).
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
    /// The race profile gives a penalty at the start of the next heat, or
    /// the next run of a qualifying: to whoever drives there on track lane
    /// `lane`, after a false start or a chaos button before it. The start
    /// that gives it writes its own `Penalty`. Not in journals written
    /// before 0.4.0, where a crash dropped it.
    PenaltyWaits {
        lane: usize,
        penalty: PenaltyDto,
        source: PenaltySource,
        /// For a chaos button that several lanes share.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        shared: bool,
        at_ms: u64,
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
    /// `heat` of a race in heats, or run `heat` of a qualifying by run).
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
    /// Race control entered the metre laps of the race or heat whose time
    /// ran out, in marks by track lane, `None` where nothing was given.
    /// Journals of 0.3.0 and older have a number for every lane.
    MetreLaps {
        marks: Vec<Option<u32>>,
        at_ms: u64,
        /// Who gave it, for the event log; `None` without a login.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    /// Race control noted where the cars stood after heat `heat`, in marks
    /// by track lane; `None` took a note back.
    Positions {
        heat: usize,
        marks: Vec<Option<u32>>,
        at_ms: u64,
        /// Who gave it; `None` without a login.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    /// Race control ended a race with the metre laps still missing, by
    /// driver in a race in heats, else by lane; whoever is missing here got
    /// 0.
    EndWithMetreLaps {
        metre_laps: Vec<DriverMetreLapDto>,
        at_ms: u64,
        /// When, in UTC (RFC 3339).
        utc: String,
        /// Who gave it, for the event log; `None` without a login.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    /// The heat under way, whose time ran out for the metre lap, ended by
    /// itself as the clock went on, as none of its drivers owes one. From
    /// then on nothing reported late counts for it, so a replay must end it
    /// at the same point. Likewise a practice whose time ran out after all
    /// who drove had made way for others.
    HeatRolledOut { at_ms: u64 },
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
    /// Race control changed who drives in the practice under way: the field
    /// from then on, as `Begin` has it, and the lanes that got another
    /// driver, or nobody (none if only those waiting changed).
    PracticeLanes {
        lanes: Vec<LaneEntry>,
        entrants: Vec<EntrantDto>,
        /// The lane of each of `entrants`, if they have one.
        places: Vec<Option<usize>>,
        changed: Vec<usize>,
        at_ms: u64,
        /// Who gave it, for the event log; `None` without a login.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<CommandGiver>,
    },
    /// `kind` was logged for the run's event log on `lane` (from 0) or the
    /// whole race, about `device` if any: what replaying the other entries
    /// does not rebuild, such as the start lights.
    Logged {
        kind: ResultEventKind,
        lane: Option<usize>,
        /// Every lane of a chaos switch that several share, `lane` the
        /// first of them; left out for one lane or none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lanes: Vec<usize>,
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

/// The journal changes not written yet: those of a write that failed, e.g.
/// on a full disk, are written first the next time, so the journal keeps
/// every entry in order instead of a gap that a replay would not notice.
#[derive(Debug, Default)]
pub struct JournalBacklog {
    changes: Vec<JournalChange>,
}

impl JournalBacklog {
    /// Writes the changes held, then `changes` and the race clock
    /// (`clock_ms`) with `write`, in one go; if that fails, holds them all
    /// for the next time. A clear makes what came before it moot.
    pub fn write<E>(
        &mut self,
        changes: Vec<JournalChange>,
        clock_ms: Option<u64>,
        write: impl FnOnce(&[JournalWrite<'_>]) -> Result<(), E>,
    ) -> Result<(), E> {
        self.changes.extend(changes);
        if let Some(clear) = self
            .changes
            .iter()
            .rposition(|change| *change == JournalChange::Clear)
        {
            self.changes.drain(..clear);
        }
        let entries: Vec<Option<String>> = self
            .changes
            .iter()
            .map(|change| match change {
                JournalChange::Append(entry) => {
                    Some(serde_json::to_string(entry).expect("entries serialize"))
                }
                JournalChange::Clear => None,
            })
            .collect();
        let writes: Vec<JournalWrite<'_>> = entries
            .iter()
            .map(|entry| match entry {
                Some(entry) => JournalWrite::Append(entry),
                None => JournalWrite::Clear,
            })
            .chain(clock_ms.map(JournalWrite::Clock))
            .collect();
        if writes.is_empty() {
            return Ok(());
        }
        write(&writes)?;
        self.changes.clear();
        Ok(())
    }

    /// How many changes are held, not written yet.
    pub fn held(&self) -> usize {
        self.changes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::DriverRef;

    fn pass(at_ms: u64) -> JournalChange {
        JournalChange::Append(Box::new(JournalEntry::Pass {
            lane: 0,
            at_ms,
            device: None,
        }))
    }

    /// What `writes` would leave in the journal, as text.
    fn written(writes: &[JournalWrite<'_>]) -> Vec<String> {
        writes
            .iter()
            .map(|write| match write {
                JournalWrite::Append(entry) => entry.to_string(),
                JournalWrite::Clear => "clear".into(),
                JournalWrite::Clock(at_ms) => format!("clock {at_ms}"),
            })
            .collect()
    }

    #[test]
    fn changes_not_written_are_written_first_the_next_time() {
        let mut backlog = JournalBacklog::default();
        let mut tried = Vec::new();
        let failed = backlog.write(vec![pass(1_000)], Some(1_000), |writes| {
            tried = written(writes);
            Err("disk full")
        });
        assert_eq!(failed, Err("disk full"));
        assert_eq!(tried.len(), 2);
        assert_eq!(backlog.held(), 1);
        let mut done = Vec::new();
        backlog
            .write(vec![pass(2_000)], None, |writes| {
                done = written(writes);
                Ok::<_, &str>(())
            })
            .unwrap();
        assert_eq!(done.len(), 2);
        assert!(done[0].contains(r#""at_ms":1000"#) && done[1].contains(r#""at_ms":2000"#));
        assert_eq!(backlog.held(), 0);
        // Nothing held, nothing to write.
        let mut called = false;
        backlog
            .write(Vec::new(), None, |_| {
                called = true;
                Ok::<_, &str>(())
            })
            .unwrap();
        assert!(!called);
    }

    #[test]
    fn a_clear_makes_the_changes_held_before_it_moot() {
        let mut backlog = JournalBacklog::default();
        let _ = backlog.write(vec![pass(1_000)], None, |_| Err(()));
        let mut done = Vec::new();
        backlog
            .write(
                vec![pass(2_000), JournalChange::Clear, pass(0)],
                None,
                |writes| {
                    done = written(writes);
                    Ok::<_, ()>(())
                },
            )
            .unwrap();
        assert_eq!(done.len(), 2);
        assert_eq!(done[0], "clear");
        assert!(done[1].contains(r#""at_ms":0"#));
    }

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
    fn a_driver_is_journaled_with_the_first_and_last_name() {
        let lena = DriverRef {
            id: 7,
            name: "Anna Lena".into(),
            first_name: "Anna Lena".into(),
            last_name: None,
            short_name: "ALE".into(),
            spoken_name: None,
            photo: None,
            melody: None,
            birth_year: None,
            known_year: None,
        };
        let json = serde_json::to_string(&lena).unwrap();
        assert_eq!(serde_json::from_str::<DriverRef>(&json).unwrap(), lena);
        // One name alone, as versions before 0.1.0 journaled it, is not
        // read.
        let old = serde_json::json!({"id": 7, "name": "Anna Berg", "short_name": "ABC",
                                     "spoken_name": null, "photo": null});
        assert!(serde_json::from_value::<DriverRef>(old).is_err());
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
                lanes: Vec::new(),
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
                lanes: Vec::new(),
                at_ms: 8_000,
                device: None
            }
        );
        // One lane is still written as then, several beside the first.
        assert_eq!(
            serde_json::to_string(&chaos).unwrap(),
            r#"{"type":"chaos","lane":1,"at_ms":8000}"#
        );
        let shared = JournalEntry::Chaos {
            lane: Some(0),
            lanes: vec![0, 1],
            at_ms: 8_000,
            device: None,
        };
        let json = serde_json::to_string(&shared).unwrap();
        assert_eq!(
            json,
            r#"{"type":"chaos","lane":0,"lanes":[0,1],"at_ms":8000}"#
        );
        assert_eq!(serde_json::from_str::<JournalEntry>(&json).unwrap(), shared);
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
