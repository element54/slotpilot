//! The metre lap: when the time of a race (or heat) ending with it runs
//! out, race control enters how far each car got on its last lap.

use super::*;

impl Session {
    /// Enters the metre laps of the race or heat whose time ran out, in
    /// marks by track lane (a lane missing counts 0), now: it is over
    /// then. For race control. More marks than the track has lanes are
    /// refused as invalid.
    pub fn enter_metre_laps(&mut self, marks: &[u32]) -> Result<(), SessionError> {
        if marks.len() > self.track.lanes.len() {
            return Err(SessionError::Invalid);
        }
        let now = self.now();
        self.advance(now);
        self.enter_metre_laps_at(marks, now)
    }

    /// Enters `marks` at `at`: journals them, announces the end of the
    /// race or heat and asks for its result to be saved.
    pub(super) fn enter_metre_laps_at(
        &mut self,
        marks: &[u32],
        at: Timestamp,
    ) -> Result<(), SessionError> {
        let driving = self.heat_under_way();
        // The time ran out where nobody looked yet.
        self.observe(at);
        match &mut self.heat {
            Some(Heat::Race { race, .. }) => race.enter_metre_laps(marks, at).map_err(refused)?,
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
}
