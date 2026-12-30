//! Pit stops, fuel, tires and the weather.

use super::*;

impl Session {
    /// The tire and rain rules a run under the chosen profiles goes by:
    /// none on a track without a refuel point, where no car could change
    /// tires; the rain's seed from the run's id, which the journal keeps,
    /// so a replay gets the same weather. A run begun by older rules keeps
    /// to them.
    pub(super) fn simulation(
        &self,
        mut tires: Option<TireRules>,
        rain: Option<RainRules>,
    ) -> (Option<TireRules>, Option<RainRules>) {
        if !self.has_refuel_point() {
            return (None, None);
        }
        if let Some(tires) = &mut tires {
            // Before, every long enough stand changed tires without wear.
            tires.change_fitting = self.rules_version < 8;
        }
        let seed = self.run.as_ref().map_or(0, |run| rain_seed(&run.id));
        let rain = rain.map(|rain| RainRules {
            seed,
            // Before, rain at random came on a grid (see `restore`).
            grid: rain.grid.filter(|_| self.rules_version < 11),
            ..rain
        });
        (tires, rain)
    }

    /// Whether any lane of the chosen track has a refuel point.
    fn has_refuel_point(&self) -> bool {
        (0..self.track.lanes.len()).any(|lane| self.refuel_place(lane).is_some())
    }

    /// The tire rules for the race views, if races and practice have tires
    /// (tire wear, or rain).
    pub(super) fn tire_rules_dto(&self) -> Option<TireRulesDto> {
        let tires = self.profile().rules.tires.as_ref()?;
        self.has_refuel_point().then(|| TireRulesDto {
            wear: tires.wear,
            reminders: tires.reminders.clone(),
            worn_level: if tires.wear {
                tires.worn_level.clamp(0.0, 100.0).round() as u8
            } else {
                0
            },
            change_ms: saturating_millis(tires.change_time),
        })
    }

    /// The weather at `now`, if races and practice have rain: dry unless a
    /// race, practice or heat with rain is under way.
    pub(super) fn weather_dto(&self, now: Timestamp) -> Option<WeatherDto> {
        if self.profile().rules.rain.is_none() || !self.has_refuel_point() {
            return None;
        }
        let race = match &self.heat {
            Some(Heat::Race { race, .. }) => Some(race),
            Some(Heat::Practice { practice, .. }) => Some(practice.race()),
            Some(Heat::Meeting { meeting, .. }) => meeting.heat_race(),
            _ => None,
        }
        .filter(|race| !race.is_over());
        let Some(race) = race else {
            return Some(WeatherDto {
                rain: false,
                coming: None,
            });
        };
        let elapsed = race.elapsed(now);
        Some(WeatherDto {
            rain: race.wet(),
            coming: race.weather_coming().map(|(rain, at)| WeatherComingDto {
                rain,
                in_ms: saturating_millis(at.saturating_sub(elapsed)),
            }),
        })
    }

    /// `standings` with each driver's pit stops (none in setup), and in
    /// races those the race profile still requires of a driver not done
    /// yet.
    pub(super) fn with_pit_stops(
        &self,
        mut standings: Vec<StandingDto>,
        heat: Option<usize>,
        state: RaceStatus,
    ) -> Vec<StandingDto> {
        let race = matches!(self.heat, Some(Heat::Race { .. } | Heat::Meeting { .. }));
        let min = self.profile().pit_stops.min.filter(|_| race);
        let over = matches!(state, RaceStatus::Over | RaceStatus::BetweenRuns);
        for standing in &mut standings {
            // In setup the stops of the run before are no one's.
            let count = match &self.heat {
                Some(Heat::Practice { practice, .. }) => (practice.stint_on(standing.lane))
                    .and_then(|stint| practice.driver_of(stint))
                    .map_or_else(Vec::new, |driver| practice.stints_of(driver))
                    .into_iter()
                    .map(|stint| self.pits.count((heat, stint)))
                    .sum(),
                Some(_) => self.pits.count((heat, standing.lane)),
                None => 0,
            };
            standing.pit_stops = count;
            let done = over || standing.finished || standing.disqualified;
            standing.pit_stops_open = min
                .filter(|_| !done)
                .map(|min| (min.stops as usize).saturating_sub(count));
        }
        standings
    }

    /// Whether the car on `lane` makes its pit stops at a refuel point
    /// apart from start/finish; else over start/finish.
    pub(super) fn pits_apart(&self, lane: usize) -> bool {
        matches!(
            self.refuel_place(lane),
            Some(RefuelPlace::Sensor | RefuelPlace::Zone)
        )
    }

    /// The car on `lane` arrived at its pit at `at`: a stand begins if the
    /// run was under way then and its driver still drives.
    pub(super) fn pit_arrive(&mut self, lane: usize, at: Timestamp) {
        if self.heat.as_ref().is_none_or(|heat| !heat.counts_at(at)) {
            return;
        }
        let Some((driver, laps)) = self.driving(lane) else {
            return;
        };
        let clock = Duration::from_millis(self.moment(at).elapsed_ms);
        self.pits.arrive(lane, at, clock, driver, laps);
    }

    /// The car on `lane` left its pit at `at`: a pit stop if it stood long
    /// enough, logged, announced and held against the race profile's
    /// limit.
    pub(super) fn pit_leave(&mut self, lane: usize, at: Timestamp) {
        let pit_stops = self.profile().pit_stops;
        let Some((driver, stop)) = self.pits.leave(lane, at, pit_stops.min_stand) else {
            return;
        };
        let place = match self.refuel_place(lane) {
            Some(place @ (RefuelPlace::Sensor | RefuelPlace::Zone)) => place,
            _ => RefuelPlace::StartFinish,
        };
        let moment = self.moment(at);
        self.log.pit_stop(lane, &stop, place, &moment);
        self.say_now(AnnouncementDto::PitStop {
            lane: self.row_of_driver(driver, lane),
            stood_ms: saturating_millis(stop.stood),
        });
        self.change_at_pit(lane, at);
        let Some(max) = pit_stops.max else {
            return;
        };
        if !matches!(self.heat, Some(Heat::Race { .. } | Heat::Meeting { .. })) {
            return;
        }
        let count = self.pits.count(driver);
        match max.then {
            PitExcess::NoRefuel if count >= max.stops as usize => match &mut self.heat {
                Some(Heat::Race { race, .. }) => race.bar_refuel(lane, at),
                Some(Heat::Meeting { meeting, .. }) => meeting.bar_refuel(lane, at),
                _ => {}
            },
            // Journaled: a replay gives it from the journal.
            PitExcess::Penalty(penalty) if count > max.stops as usize && self.replay.is_none() => {
                let _ = self.penalize(lane, driver.0, penalty, None, PenaltySource::PitStops, at);
            }
            _ => {}
        }
    }

    /// Gives each driver done (finished, or the race or heat over) who
    /// made fewer pit stops than the race profile requires the penalty
    /// once for each one missing; once per driver.
    pub(super) fn check_pit_minimum(&mut self, at: Timestamp) {
        let Some(min) = self.profile().pit_stops.min else {
            return;
        };
        let heat = match &self.heat {
            Some(Heat::Race { .. }) => None,
            Some(Heat::Meeting { meeting, .. }) => match latest_heat(meeting) {
                Some(heat) => Some(heat),
                None => return,
            },
            _ => return,
        };
        let snapshot = self.snapshot_at(at);
        let over = matches!(snapshot.state, RaceStatus::Over | RaceStatus::BetweenRuns);
        let mut missing = Vec::new();
        for standing in &snapshot.standings {
            let done = over || standing.finished;
            if !done || standing.disqualified || standing.laps == 0 {
                continue;
            }
            let driver = (heat, standing.lane);
            if !self.pits.settle(driver) {
                continue;
            }
            let short = (min.stops as usize).saturating_sub(self.pits.count(driver));
            missing.extend(std::iter::repeat_n(standing.lane, short));
        }
        // Journaled: a replay gives them from the journal.
        if self.replay.is_some() {
            return;
        }
        for lane in missing {
            let _ = self.penalize(lane, heat, min.penalty, None, PenaltySource::PitStops, at);
        }
    }

    /// Where the car on track lane `lane` refuels; `None` for a lane that
    /// does not.
    /// With a Control Unit's pit lane, every lane that refuels does so
    /// there, as at a refuel sensor.
    pub(super) fn refuel_place(&self, lane: usize) -> Option<RefuelPlace> {
        let refuel = self.track.lanes.get(lane)?.refuel;
        if self.stops_in_pit_lane() && refuel != LaneRefuel::Nowhere {
            return Some(RefuelPlace::Sensor);
        }
        match refuel {
            LaneRefuel::StartFinish => Some(RefuelPlace::StartFinish),
            LaneRefuel::Sensor { .. } => Some(RefuelPlace::Sensor),
            LaneRefuel::Zone { .. } => Some(RefuelPlace::Zone),
            LaneRefuel::Nowhere => None,
        }
    }
}
