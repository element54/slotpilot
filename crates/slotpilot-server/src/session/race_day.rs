//! A race evening begins, or goes on after it was closed: its track, its
//! drivers and what its section drives take the place of what was chosen in
//! setup, all of it or nothing.

use std::collections::BTreeSet;

use super::*;

/// What a race evening sets up in the session.
#[derive(Debug, Default)]
pub struct DaySetup {
    /// The track profile's id; `None`: the one chosen.
    pub track: Option<String>,
    /// Who drives; `None`: the field as it is.
    pub entrants: Option<Vec<EntrantDto>>,
    /// The kind and race profile of the section next, if one is.
    pub section: Option<(SessionKind, String)>,
}

impl Session {
    /// Whether there is a track profile `id` to choose.
    pub fn has_track(&self, id: &str) -> bool {
        find(&self.tracks, id, |track| &track.id).is_ok()
    }

    /// The run of the last qualifying, if known.
    pub fn qualifying_run(&self) -> Option<&str> {
        self.qualifying_run.as_deref()
    }

    /// Takes the qualifying of run `run`, saved as `result`, for the last
    /// one: its order and its best laps are those the next race starts by.
    pub fn take_qualifying(&mut self, run: String, result: &RaceResult) {
        let ranked = || {
            let entries = result.entries.iter();
            entries.filter_map(|entry| Some((entry.driver.as_ref()?.id, entry)))
        };
        self.qualifying_result = Some(ranked().map(|(id, _)| id).collect());
        self.qualifying_best = ranked()
            .filter(|(_, entry)| !entry.disqualified)
            .filter_map(|(id, entry)| Some((id, (entry.best_lap_s? * 1_000.0).round() as u64)))
            .collect();
        self.qualifying_run = Some(run);
        self.forget_pending();
        self.seats_changed();
    }

    /// Sets up `day`; only while the session waits in setup. Everything is
    /// checked first, so refused it changes nothing. A field of other
    /// drivers than before gets the lanes in its order. Neither lengths set in
    /// setup nor the start order by the qualifying of another day last into
    /// a day that begins.
    pub fn set_up_day(&mut self, day: DaySetup) -> Result<(), SessionError> {
        if !self.waits_in_setup() || self.importing {
            return Err(SessionError::NotAllowed);
        }
        if let Some(track) = &day.track {
            find(&self.tracks, track, |track| &track.id)?;
        }
        if let Some((_, race)) = &day.section {
            find(&self.races, race, |race| &race.id)?;
        }
        if let Some(entrants) = &day.entrants {
            Field::new(0).set(entrants.clone())?;
        }
        if let Some(track) = &day.track {
            self.select_track(track)?;
        }
        if let Some(entrants) = day.entrants {
            let before: BTreeSet<_> = self.entrant_ids().iter().map(|id| id.driver).collect();
            let after: BTreeSet<_> = entrants.iter().map(|entrant| entrant.driver.id).collect();
            if after != before {
                self.set_entrants(Vec::new())?;
            }
            self.set_entrants(entrants)?;
        }
        if let Some((kind, race)) = day.section {
            self.select_race(&race)?;
            self.select_kind(kind)?;
            for kind in [
                SessionKind::Practice,
                SessionKind::Qualifying,
                SessionKind::Race,
            ] {
                // `Invalid` for a kind without a length: none is set.
                let _ = self.set_length(kind, None);
            }
            if self.order == StartOrder::Qualifying {
                self.set_start_order(StartOrder::default())?;
            }
        }
        Ok(())
    }
}
