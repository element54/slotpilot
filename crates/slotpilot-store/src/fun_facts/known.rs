//! What the kinds of facts share: the activity of all time, and what each
//! driver did in the results.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use slotpilot_import::is_placeholder;

use super::FactSource;
use super::milestones::{MilestoneOf, last_round};
use crate::activity::{Activity, ActivityQuery, OwnRun, Starter};
use crate::calendar::{Day, LocalTime};
use crate::lap_log::LapSums;
use crate::results::{ResultDriver, ResultKind, ResultProfile};
use crate::statistics::{RunFacts, StatisticsFilter};

/// What a driver did here until today, counted as in the activity.
#[derive(Debug, Default)]
pub(super) struct Career {
    pub laps: u64,
    pub races: usize,
    pub wins: usize,
    /// When they last drove, in any run.
    pub last: Option<Day>,
    pub first_race: Option<Day>,
    pub race_days: BTreeSet<Day>,
    pub laps_by_day: BTreeMap<Day, u64>,
    /// By track, those on no known lane too.
    pub laps_by_lane: BTreeMap<(String, Option<usize>), u64>,
    /// The last round number reached of each, and when.
    pub reached: BTreeMap<MilestoneOf, (u64, Day)>,
}

impl Career {
    pub fn count(&self, of: MilestoneOf) -> u64 {
        match of {
            MilestoneOf::Laps => self.laps,
            MilestoneOf::Races => self.races as u64,
            MilestoneOf::Wins => self.wins as u64,
        }
    }

    fn note_round_numbers(&mut self, before: [u64; 3], day: Day) {
        for (of, before) in MilestoneOf::ALL.into_iter().zip(before) {
            if let Some(number) = last_round(of, self.count(of)).filter(|&n| n > before) {
                self.reached.insert(of, (number, day));
            }
        }
    }
}

pub(super) struct Known<'a> {
    pub source: &'a FactSource<'a>,
    pub today: Day,
    /// Everything ever driven here.
    pub all: Activity,
    /// Whoever may be named, by id.
    careers: BTreeMap<i64, Career>,
    tracks: BTreeMap<String, ResultProfile>,
    several_tracks: bool,
}

impl<'a> Known<'a> {
    pub fn new(source: &'a FactSource<'a>) -> Self {
        let all = ActivityQuery {
            filter: StatisticsFilter::default(),
            period: None,
            now: source.now,
        };
        let laps = source.activity.laps();
        let driven_on: HashSet<Option<&String>> = (laps.laps.iter())
            .map(|sum| laps.drives[sum.drive].track.as_ref())
            .chain(laps.deleted.iter().map(|sum| sum.track.as_ref()))
            .collect();
        let mut known = Self {
            today: source.time.day(source.now),
            all: (source.activity).activity(&all, source.lengths, source.time),
            careers: BTreeMap::new(),
            tracks: BTreeMap::new(),
            several_tracks: driven_on.len() > 1,
            source,
        };
        for (own, run) in known.runs() {
            let (id, track) = (run.track.id.clone(), run.track.clone());
            known.tracks.insert(id, track);
            known.count(own, run);
        }
        let names = source.activity.names();
        (known.careers)
            .retain(|id, _| names.get(id).is_some_and(|driver| !stands_in(&driver.name)));
        known
    }

    /// Counts `run` for everyone in it.
    fn count(&mut self, own: &OwnRun, run: &RunFacts) {
        let raced = run.race || run.kind == ResultKind::Heat;
        let mut before: BTreeMap<i64, [u64; 3]> = BTreeMap::new();
        for entry in &run.entries {
            let drove = entry.drove.iter().filter(|drove| drove.laps > 0);
            let on_lanes = drove.clone();
            let drove = drove.filter_map(|drove| Some((drove.driver.as_ref()?.id, drove.laps)));
            let took_part = entry
                .people()
                .filter(|_| raced)
                .map(|person| (person.id, 0));
            for (id, _) in drove.clone().chain(took_part) {
                let career = self.careers.entry(id).or_default();
                let counts = || MilestoneOf::ALL.map(|of| career.count(of));
                before.entry(id).or_insert_with(counts);
                career.last = career.last.max(Some(own.day));
            }
            for (id, laps) in drove {
                let career = self.careers.entry(id).or_default();
                let laps = laps as u64;
                career.laps += laps;
                *career.laps_by_day.entry(own.day).or_default() += laps;
            }
            for drove in on_lanes {
                let Some(driver) = &drove.driver else {
                    continue;
                };
                let career = self.careers.entry(driver.id).or_default();
                for &(lane, laps) in &drove.lanes {
                    let lane = (run.track.id.clone(), lane);
                    *career.laps_by_lane.entry(lane).or_default() += laps as u64;
                }
            }
            for person in entry.people().filter(|_| raced) {
                let career = self.careers.entry(person.id).or_default();
                if own.race_day {
                    career.race_days.insert(own.day);
                }
                if run.race {
                    career.races += 1;
                    career.wins += usize::from(entry.place == Some(1));
                    let first = career.first_race.get_or_insert(own.day);
                    *first = own.day.min(*first);
                }
            }
        }
        for (id, before) in before {
            let career = self.careers.entry(id).or_default();
            career.note_round_numbers(before, own.day);
        }
    }

    pub fn time(&self) -> &'a LocalTime {
        self.source.time
    }

    pub fn laps(&self) -> &'a LapSums {
        self.source.activity.laps()
    }

    /// The runs driven here, oldest first.
    pub fn runs(&self) -> impl Iterator<Item = (&'a OwnRun, &'a RunFacts)> + use<'a> {
        static ALL: StatisticsFilter = StatisticsFilter {
            from: None,
            to: None,
            track: None,
            runs: None,
        };
        self.source.activity.runs(&ALL)
    }

    /// The day the run of a saved result began.
    pub fn day_of(&self, result: i64) -> Option<Day> {
        let mut runs = self.runs();
        runs.find(|(_, run)| run.result == result)
            .map(|(own, _)| own.day)
    }

    /// Everyone who may be named, with what they did.
    pub fn careers(&self) -> impl Iterator<Item = (&ResultDriver, &Career)> {
        self.careers
            .iter()
            .map(|(id, career)| (self.name(*id), career))
    }

    /// What driver `id` did; `None` for whoever is not to be named.
    pub fn career(&self, id: i64) -> Option<&Career> {
        self.careers.get(&id)
    }

    /// How driver `id`, who has a [career](Self::career), is called.
    pub fn name(&self, id: i64) -> &'a ResultDriver {
        &self.source.activity.names()[&id]
    }

    /// The starter if they may be named: a team by its name.
    pub fn starter(&self, starter: &Starter) -> Option<Starter> {
        match &starter.team {
            Some(team) => Some(Starter {
                driver: None,
                team: Some(team.clone()).filter(|team| !stands_in(team)),
            })
            .filter(|starter| starter.team.is_some()),
            None => {
                let id = starter.driver.as_ref()?.id;
                self.career(id)?;
                Some(Starter {
                    driver: Some(self.name(id).clone()),
                    team: None,
                })
            }
        }
    }

    /// The track of a fact: `Some(None)` if there is only one, so that it
    /// need not be named, `None` if its name is not known.
    #[allow(clippy::option_option)]
    pub fn track(&self, id: &str) -> Option<Option<ResultProfile>> {
        if !self.several_tracks {
            return Some(None);
        }
        let track = self.tracks.get(id)?;
        Some(Some(track.clone()).filter(|track| !track.name.is_empty())).filter(Option::is_some)
    }

    /// A number by chance for `about`, the same all day.
    pub fn chance(&self, about: &str) -> u64 {
        // FNV-1a, its bits mixed as in SplitMix64.
        let day = self.today.0.to_le_bytes();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in day.iter().chain(about.as_bytes()) {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
        hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        hash ^ (hash >> 31)
    }
}

/// Whether `name` is nobody's.
fn stands_in(name: &str) -> bool {
    name.trim().is_empty() || is_placeholder(name)
}
