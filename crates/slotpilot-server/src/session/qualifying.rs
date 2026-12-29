//! Qualifying: who takes part and who drives where, by run.
//!
//! The core numbers the participants; [`Qualifiers`] says who they are.
//! Everything else in the session knows them by their standings row, so the
//! numbers go no further than the places that ask the core.

use super::*;

impl Session {
    /// A qualifying by the chosen profiles for the drivers of the lanes, no
    /// run started yet, with who its participants are.
    pub(super) fn plan_qualifying(&self) -> Result<(Qualifying, Qualifiers), SessionError> {
        let lanes = self.track.lanes.len();
        let profile = self.profile();
        let qualifiers = Qualifiers::of_lanes(&self.lane_entries, lanes);
        let format = qualifiers.format(profile.qualifying.style, lanes);
        Qualifying::new(self.track_settings(), profile.qualifying_rules(), format)
            .map(|qualifying| (qualifying, qualifiers))
            .map_err(|_| SessionError::UnknownLane)
    }

    /// Begins a qualifying, with the first run under way from `now`.
    pub(super) fn begin_qualifying(
        &mut self,
        now: Timestamp,
        restart: bool,
    ) -> Result<Heat, SessionError> {
        let (mut qualifying, qualifiers) = self.plan_qualifying()?;
        qualifying.start_run(now).map_err(refused)?;
        let (announcer, events) = if restart {
            QualifyingAnnouncer::restart(&qualifying)
        } else {
            QualifyingAnnouncer::start(&qualifying)
        };
        for event in events
            .into_iter()
            .filter_map(|event| qualifying_announcement_dto(event, &qualifiers))
        {
            self.say(event, now);
        }
        Ok(Heat::Qualifying {
            qualifying: Box::new(qualifying),
            qualifiers,
            announcer,
        })
    }

    /// The standings row of whoever drives on track lane `lane` now: the
    /// lane, in qualifying the participant's of the run under way or next
    /// to start.
    pub(super) fn row_of_lane(&self, lane: usize) -> Option<usize> {
        match &self.heat {
            Some(Heat::Race { .. } | Heat::Meeting { .. }) => Some(lane),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => qualifiers.row_on(qualifying, qualifying.current_run(), lane),
            _ => None,
        }
    }

    /// The standings row of whoever drives on track lane `lane`, or drove
    /// there last while nobody does: the lane, in qualifying the
    /// participant's.
    pub(super) fn row_logged(&self, lane: usize) -> Option<usize> {
        match &self.heat {
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => qualifiers.row_on(qualifying, qualifying.latest_run(), lane),
            _ => Some(lane),
        }
    }

    /// The standings row that race events name for whoever drives on track
    /// lane `lane`, or will at the next start; the lane itself if nobody
    /// does.
    pub(super) fn row_named(&self, lane: usize) -> usize {
        let row = match (&self.heat, self.kind) {
            (None, SessionKind::Qualifying) => {
                self.plan_qualifying()
                    .ok()
                    .and_then(|(qualifying, qualifiers)| {
                        qualifiers.row_on(&qualifying, qualifying.current_run(), lane)
                    })
            }
            _ => self.row_of_lane(lane),
        };
        row.unwrap_or(lane)
    }

    /// Who standings row `row` is in what the log is of (between heats the
    /// last one driven).
    pub(super) fn entry_of_row(&self, row: usize) -> Option<LaneEntry> {
        match self.heat.as_ref().and_then(Heat::qualifiers) {
            Some(qualifiers) => qualifiers.entry_of_row(row).cloned(),
            None => {
                let lanes = self.shown_lane_entries(self.heat_logged());
                lanes.get(row).cloned()
            }
        }
    }
}
