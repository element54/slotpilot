//! The metre lap: when the time of a race (or heat) ending with it runs
//! out, race control enters how far each car got on its last lap; between
//! the heats of a race in heats where the cars go on from, and at an early
//! end the metre laps still missing.

use super::*;

impl Session {
    /// Enters the metre laps of the race or heat whose time ran out, in
    /// marks by track lane (a lane missing or `None` counts 0), now: it is
    /// over then. In a race in heats only those of drivers with no more
    /// heat to come count; the others, as far as given, are where their
    /// cars go on from. For race control. Marks are refused as
    /// [`check_marks`](Self::check_marks) says. A journal replays what was
    /// entered without asking again.
    pub fn enter_metre_laps(&mut self, marks: &[Option<u32>]) -> Result<(), SessionError> {
        self.check_marks(marks)?;
        let now = self.now();
        self.advance(now);
        self.enter_metre_laps_at(marks, now)
    }

    /// Whether the time of the heat under way ran out and it is over by
    /// itself once the cars have rolled out: nobody in it owes a metre lap.
    /// Until then the clock has to go on.
    pub fn rolling_out(&self) -> bool {
        let Some(Heat::Meeting { meeting, .. }) = &self.heat else {
            return false;
        };
        let owed = |heat: usize| {
            let seats = &meeting.heats()[heat].seats;
            (seats.iter()).any(|seat| meeting.owes_metre_lap(heat, seat.lane))
        };
        meeting.state() == MeetingState::TimeUp
            && meeting.current_heat().is_some_and(|heat| !owed(heat))
    }

    /// Whether the track has `marks`, one per track lane: more than it has
    /// lanes are invalid, and a mark it does not have is refused, as far as
    /// its profile says how many a lap has ([`SessionError::MarkTooLarge`]).
    fn check_marks(&self, marks: &[Option<u32>]) -> Result<(), SessionError> {
        if marks.len() > self.track.lanes.len() {
            return Err(SessionError::Invalid);
        }
        self.check_mark_sizes(marks.iter().copied().flatten())
    }

    fn check_mark_sizes(&self, mut marks: impl Iterator<Item = u32>) -> Result<(), SessionError> {
        match self.track.marks_per_lap {
            Some(per_lap) if marks.any(|mark| mark >= per_lap) => Err(SessionError::MarkTooLarge),
            _ => Ok(()),
        }
    }

    /// Enters `marks` at `at`: journals them, announces the end of the
    /// race or heat and asks for its result to be saved.
    pub(super) fn enter_metre_laps_at(
        &mut self,
        marks: &[Option<u32>],
        at: Timestamp,
    ) -> Result<(), SessionError> {
        let driving = self.heat_under_way();
        // The time ran out where nobody looked yet.
        self.observe(at);
        match &mut self.heat {
            Some(Heat::Race { race, .. }) => {
                let marks: Vec<_> = marks.iter().map(|marks| marks.unwrap_or(0)).collect();
                race.enter_metre_laps(&marks, at).map_err(refused)?;
            }
            Some(Heat::Meeting { meeting, .. }) => {
                meeting.enter_metre_laps(marks, at).map_err(refused)?;
            }
            _ => return Err(SessionError::NotAllowed),
        }
        self.journal(JournalEntry::MetreLaps {
            marks: marks.to_vec(),
            at_ms: at.as_millis(),
            by: self.giver(),
        });
        self.announce_end_of(driving, at);
        self.observe(at);
        self.check_power(at, false);
        Ok(())
    }

    /// Notes or corrects where the cars stood after heat `heat` of a race
    /// in heats, which is driven, in marks by track lane: `None` takes a
    /// note back, lanes left out keep theirs. For race control; the marks
    /// are checked as those of [`enter_metre_laps`](Self::enter_metre_laps).
    pub fn note_positions(
        &mut self,
        heat: usize,
        marks: &[Option<u32>],
    ) -> Result<(), SessionError> {
        self.check_marks(marks)?;
        let now = self.now();
        self.advance(now);
        self.note_positions_at(heat, marks, now)
    }

    /// Notes `marks` at `at` and journals them.
    pub(super) fn note_positions_at(
        &mut self,
        heat: usize,
        marks: &[Option<u32>],
        at: Timestamp,
    ) -> Result<(), SessionError> {
        // The heat may have ended by itself where nobody looked yet.
        self.observe(at);
        let Some(Heat::Meeting { meeting, .. }) = &mut self.heat else {
            return Err(SessionError::NotAllowed);
        };
        meeting.note_positions(heat, marks).map_err(refused)?;
        self.journal(JournalEntry::Positions {
            heat,
            marks: marks.to_vec(),
            at_ms: at.as_millis(),
            by: self.giver(),
        });
        Ok(())
    }

    /// Ends the race under way as [`Command::End`] does, with the metre laps
    /// `given` still missing, by driver in a race in heats, else by lane;
    /// whoever of them is missing gets 0. For race control. A driver not in
    /// the race or a lane the track does not have is invalid, and marks are
    /// refused as those of [`enter_metre_laps`](Self::enter_metre_laps).
    pub fn end_with_metre_laps(&mut self, given: &[DriverMetreLapDto]) -> Result<(), SessionError> {
        let lanes = self.track.lanes.len();
        let known = match &self.heat {
            Some(Heat::Meeting { entrants, .. }) => given.iter().all(|lap| {
                lap.lane.is_none()
                    && (lap.driver).is_some_and(|id| entrants.iter().any(|e| e.driver.id == id))
            }),
            Some(Heat::Race { race, .. }) if race.rules().ends_with_metre_lap() => (given.iter())
                .all(|lap| lap.driver.is_none() && lap.lane.is_some_and(|l| l < lanes)),
            _ => return Err(SessionError::NotAllowed),
        };
        if !known {
            return Err(SessionError::Invalid);
        }
        self.check_mark_sizes(given.iter().map(|lap| lap.marks))?;
        self.ending_with(given, |session| session.command(Command::End))
    }

    /// Runs `end`, which ends the race, with the metre laps `given`. A heat
    /// saved before gets the metre lap of its driver now, so it is saved
    /// again.
    pub(super) fn ending_with(
        &mut self,
        given: &[DriverMetreLapDto],
        end: impl FnOnce(&mut Self) -> Result<(), SessionError>,
    ) -> Result<(), SessionError> {
        let before = self.metre_laps_by_heat();
        self.end_metre_laps = Some(given.to_vec());
        let outcome = end(self);
        self.end_metre_laps = None;
        outcome?;
        let after = self.metre_laps_by_heat();
        let first = (0..after.len()).find(|&heat| before.get(heat) != Some(&after[heat]));
        if first.is_some() {
            self.save_again(first);
        }
        Ok(())
    }

    /// The metre laps of each heat of a race in heats, by seat.
    fn metre_laps_by_heat(&self) -> Vec<Vec<Option<u32>>> {
        let Some(Heat::Meeting { meeting, .. }) = &self.heat else {
            return Vec::new();
        };
        (0..meeting.heats().len())
            .map(|heat| {
                let results = meeting.heat_results(heat).unwrap_or_default();
                results.iter().map(|result| result.metre_lap).collect()
            })
            .collect()
    }
}

/// The metre laps `given` by lane, for `lanes` lanes: 0 where none is.
pub(super) fn by_lane(given: &[DriverMetreLapDto], lanes: usize) -> Vec<u32> {
    (0..lanes)
        .map(|lane| {
            let given = given.iter().find(|lap| lap.lane == Some(lane));
            given.map_or(0, |lap| lap.marks)
        })
        .collect()
}
