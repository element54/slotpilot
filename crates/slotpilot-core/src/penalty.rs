//! Penalties race control (or the race profile, automatically) gives a
//! driver: time added to the total, laps taken off, a stop-and-go to serve
//! at the lane's refuel point or start/finish, or disqualification.

use std::time::Duration;

/// A penalty for one driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Penalty {
    /// Added to the driver's total time.
    Time(Duration),
    /// Taken off the driver's laps. In qualifying, the driver's best laps
    /// are struck instead.
    Laps(usize),
    /// The driver must stand at the lane's refuel point (or start/finish)
    /// for a while within a number of laps, see [`StopAndGoRules`].
    StopAndGo,
    /// The driver is classified last, without a position.
    Disqualified,
}

/// The most laps race control takes off with one [`Penalty::Laps`].
pub const MAX_PENALTY_LAPS: usize = 10_000;

/// The most characters of a penalty's name: the reason race control gives
/// it for, or the name of a race profile's catalog entry.
pub const MAX_PENALTY_NAME_CHARS: usize = 60;

/// How a stop-and-go is served, from the race profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopAndGoRules {
    /// How long the car must stand still.
    pub stand: Duration,
    /// How many laps after the penalty the driver has to serve it; a
    /// driver who completes more laps first gets the replacement.
    pub within_laps: usize,
    /// Time added instead, if the stop-and-go is not served in time or the
    /// run ends before.
    pub replacement: Duration,
}

impl Default for StopAndGoRules {
    fn default() -> Self {
        Self {
            stand: Duration::from_secs(5),
            within_laps: 3,
            replacement: Duration::from_secs(20),
        }
    }
}

/// A penalty's number within its run, counting from 0 in the order given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PenaltyId(pub usize);

/// Where a penalty stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenaltyStatus {
    /// In force.
    Active,
    /// A stop-and-go still to serve, by the end of the given lap (the
    /// driver's lap count).
    Pending { by_lap: usize },
    /// A stop-and-go the driver served.
    Served,
    /// A stop-and-go not served in time: its replacement time applies.
    Replaced,
    /// Taken back by race control; it has no effect.
    Revoked,
}

/// A penalty given in a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PenaltyRecord {
    pub id: PenaltyId,
    /// The lane (or seat) of the driver, counting from 0.
    pub lane: usize,
    pub penalty: Penalty,
    /// The driver's lap count when it was given.
    pub lap: usize,
    pub status: PenaltyStatus,
}

/// Why a penalty could not be given or taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenaltyError {
    UnknownLane,
    UnknownPenalty,
    /// The penalty was already taken back.
    Revoked,
    /// This kind of penalty does not exist in this kind of run.
    NotAllowed,
    /// Penalties do not exist in this kind of run, or not now.
    NoPenalties,
}

/// A stop-and-go still to serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopAndGoDue {
    pub id: PenaltyId,
    /// Laps the driver may still complete before it is replaced; 0 means
    /// it must be served on the lap under way.
    pub laps_left: usize,
}

/// The penalties of one run: what each driver has been given and what is
/// still in force.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PenaltyBook {
    records: Vec<PenaltyRecord>,
    stop_and_go: StopAndGoRules,
}

impl PenaltyBook {
    pub fn new(stop_and_go: StopAndGoRules) -> Self {
        Self {
            records: Vec::new(),
            stop_and_go,
        }
    }

    /// Every penalty given, in order, also those taken back.
    pub fn records(&self) -> &[PenaltyRecord] {
        &self.records
    }

    /// Gives `penalty` to the driver on `lane`, who has completed `lap`
    /// laps. A stop-and-go given when the driver can no longer serve it
    /// (`open` false: finished, or the run is over) is replaced at once.
    pub fn give(&mut self, lane: usize, penalty: Penalty, lap: usize, open: bool) -> PenaltyId {
        let id = PenaltyId(self.records.len());
        let status = match penalty {
            Penalty::StopAndGo if open => PenaltyStatus::Pending {
                by_lap: lap + self.stop_and_go.within_laps,
            },
            Penalty::StopAndGo => PenaltyStatus::Replaced,
            _ => PenaltyStatus::Active,
        };
        self.records.push(PenaltyRecord {
            id,
            lane,
            penalty,
            lap,
            status,
        });
        id
    }

    /// Takes `id` back.
    pub fn revoke(&mut self, id: PenaltyId) -> Result<PenaltyRecord, PenaltyError> {
        let record = self
            .records
            .get_mut(id.0)
            .ok_or(PenaltyError::UnknownPenalty)?;
        if record.status == PenaltyStatus::Revoked {
            return Err(PenaltyError::Revoked);
        }
        record.status = PenaltyStatus::Revoked;
        Ok(*record)
    }

    /// A penalty given in this run.
    pub fn record(&self, id: PenaltyId) -> Option<&PenaltyRecord> {
        self.records.get(id.0)
    }

    fn of_lane(&self, lane: usize) -> impl Iterator<Item = &PenaltyRecord> {
        self.records
            .iter()
            .filter(move |record| record.lane == lane)
    }

    /// Time added to `lane`'s total by its penalties.
    pub fn time(&self, lane: usize) -> Duration {
        self.of_lane(lane)
            .map(|record| match (record.penalty, record.status) {
                (Penalty::Time(time), PenaltyStatus::Active) => time,
                (Penalty::StopAndGo, PenaltyStatus::Replaced) => self.stop_and_go.replacement,
                _ => Duration::ZERO,
            })
            .sum()
    }

    /// Laps taken off `lane`, adding up saturating.
    pub fn laps(&self, lane: usize) -> usize {
        self.of_lane(lane)
            .map(|record| match (record.penalty, record.status) {
                (Penalty::Laps(laps), PenaltyStatus::Active) => laps,
                _ => 0,
            })
            .fold(0, usize::saturating_add)
    }

    /// Whether the driver on `lane` is disqualified.
    pub fn disqualified(&self, lane: usize) -> bool {
        self.of_lane(lane).any(|record| {
            record.penalty == Penalty::Disqualified && record.status == PenaltyStatus::Active
        })
    }

    /// The first stop-and-go `lane` still has to serve, having completed
    /// `lap` laps.
    pub fn due(&self, lane: usize, lap: usize) -> Option<StopAndGoDue> {
        self.of_lane(lane).find_map(|record| match record.status {
            PenaltyStatus::Pending { by_lap } => Some(StopAndGoDue {
                id: record.id,
                laps_left: by_lap.saturating_sub(lap),
            }),
            _ => None,
        })
    }

    /// `lane` completed its lap number `lap`: stop-and-gos it should have
    /// served by then are replaced. Returns the replaced ones.
    pub fn lap_completed(&mut self, lane: usize, lap: usize) -> Vec<PenaltyId> {
        let mut replaced = Vec::new();
        for record in self.records.iter_mut().filter(|record| record.lane == lane) {
            if let PenaltyStatus::Pending { by_lap } = record.status
                && lap > by_lap
            {
                record.status = PenaltyStatus::Replaced;
                replaced.push(record.id);
            }
        }
        replaced
    }

    /// `lane` served its first stop-and-go still due, if any.
    pub fn serve(&mut self, lane: usize) -> Option<PenaltyId> {
        let record = self.records.iter_mut().find(|record| {
            record.lane == lane && matches!(record.status, PenaltyStatus::Pending { .. })
        })?;
        record.status = PenaltyStatus::Served;
        Some(record.id)
    }

    /// `lane` can no longer serve stop-and-gos (it finished, or the run is
    /// over): those still due are replaced. Returns the replaced ones.
    pub fn close(&mut self, lane: usize) -> Vec<PenaltyId> {
        self.lap_completed(lane, usize::MAX)
    }

    /// The run goes on where the book stood as `before`: a stop-and-go
    /// replaced since is still to serve. Everything given or taken back
    /// since stays.
    pub(crate) fn reopen(&mut self, before: &Self) {
        for (record, before) in self.records.iter_mut().zip(&before.records) {
            if record.status == PenaltyStatus::Replaced {
                record.status = before.status;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(secs: u64) -> Duration {
        Duration::from_secs(secs)
    }

    fn book() -> PenaltyBook {
        PenaltyBook::new(StopAndGoRules {
            stand: s(5),
            within_laps: 2,
            replacement: s(15),
        })
    }

    #[test]
    fn time_and_laps_add_up_per_lane() {
        let mut book = book();
        book.give(0, Penalty::Time(s(5)), 3, true);
        book.give(0, Penalty::Time(s(10)), 4, true);
        book.give(0, Penalty::Laps(1), 4, true);
        book.give(1, Penalty::Laps(2), 4, true);
        assert_eq!(book.time(0), s(15));
        assert_eq!(book.time(1), s(0));
        assert_eq!(book.laps(0), 1);
        assert_eq!(book.laps(1), 2);
    }

    #[test]
    fn laps_add_up_saturating() {
        let mut book = book();
        book.give(0, Penalty::Laps(usize::MAX - 1), 4, true);
        book.give(0, Penalty::Laps(2), 4, true);
        assert_eq!(book.laps(0), usize::MAX);
    }

    #[test]
    fn ids_count_in_order() {
        let mut book = book();
        assert_eq!(book.give(1, Penalty::Laps(1), 0, true), PenaltyId(0));
        assert_eq!(book.give(0, Penalty::Laps(1), 0, true), PenaltyId(1));
    }

    #[test]
    fn revoked_penalties_have_no_effect() {
        let mut book = book();
        let time = book.give(0, Penalty::Time(s(5)), 0, true);
        let dsq = book.give(0, Penalty::Disqualified, 0, true);
        assert!(book.disqualified(0));
        book.revoke(time).unwrap();
        book.revoke(dsq).unwrap();
        assert_eq!(book.time(0), s(0));
        assert!(!book.disqualified(0));
        assert_eq!(book.revoke(time), Err(PenaltyError::Revoked));
        assert_eq!(book.revoke(PenaltyId(7)), Err(PenaltyError::UnknownPenalty));
        assert_eq!(book.records().len(), 2);
    }

    #[test]
    fn stop_and_go_is_due_within_its_laps() {
        let mut book = book();
        let id = book.give(0, Penalty::StopAndGo, 3, true);
        assert_eq!(book.due(0, 3), Some(StopAndGoDue { id, laps_left: 2 }));
        assert!(book.lap_completed(0, 4).is_empty());
        assert!(book.lap_completed(0, 5).is_empty());
        assert_eq!(book.due(0, 5), Some(StopAndGoDue { id, laps_left: 0 }));
        assert_eq!(book.time(0), s(0));
        // Completing one more lap without serving it replaces it.
        assert_eq!(book.lap_completed(0, 6), vec![id]);
        assert_eq!(book.due(0, 6), None);
        assert_eq!(book.time(0), s(15));
    }

    #[test]
    fn served_stop_and_go_costs_no_time() {
        let mut book = book();
        let id = book.give(0, Penalty::StopAndGo, 3, true);
        assert_eq!(book.serve(1), None);
        assert_eq!(book.serve(0), Some(id));
        assert_eq!(book.record(id).unwrap().status, PenaltyStatus::Served);
        assert!(book.lap_completed(0, 9).is_empty());
        assert_eq!(book.time(0), s(0));
    }

    #[test]
    fn closing_a_lane_replaces_what_is_due() {
        let mut book = book();
        let id = book.give(0, Penalty::StopAndGo, 3, true);
        assert_eq!(book.close(0), vec![id]);
        assert_eq!(book.time(0), s(15));
    }

    #[test]
    fn stop_and_go_that_cannot_be_served_is_replaced_at_once() {
        let mut book = book();
        let id = book.give(0, Penalty::StopAndGo, 3, false);
        assert_eq!(book.record(id).unwrap().status, PenaltyStatus::Replaced);
        assert_eq!(book.time(0), s(15));
    }

    #[test]
    fn revoking_a_replaced_stop_and_go_takes_its_time_back() {
        let mut book = book();
        let id = book.give(0, Penalty::StopAndGo, 3, false);
        book.revoke(id).unwrap();
        assert_eq!(book.time(0), s(0));
    }
}
