//! Rain: phases of rain on the race clock, drawn at random by the race
//! profile or called by race control, each warned of beforehand.
//!
//! Rain is the same for the whole track. With rain at random, the time
//! until the weather turns is drawn as each phase begins, dry or wet: its
//! shortest time plus a random rest that makes the average the race
//! profile's. The rest is distributed exponentially, as if every second
//! had the same small chance to turn the weather, so nobody can tell from
//! the clock when it will. Race control may call rain or dry weather at
//! any time, also after the warning time; rain called lasts until race
//! control ends it.
//!
//! The draws come from a seed, one number per phase, so the weather is the
//! same whenever and however often [`Weather::advance`] is called: a
//! replay of a run with the same seed and calls of race control at the
//! same times has the same rain.

use std::time::Duration;

/// No phase drawn is shorter, so that the weather never flickers.
const SHORTEST_PHASE: Duration = Duration::from_secs(1);

/// Rain drawn at random: how long it stays dry and how long it rains.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RandomRain {
    /// How long it stays dry on average, from the end of rain (or the
    /// start) until it rains.
    pub average_dry: Duration,
    /// How long it rains on average.
    pub average_rain: Duration,
    /// How long it rains at least.
    pub shortest_rain: Duration,
    /// How long it stays dry at least after rain; not at the start.
    pub shortest_dry: Duration,
}

impl Default for RandomRain {
    /// What a race profile that says nothing else means.
    fn default() -> Self {
        Self {
            average_dry: Duration::from_secs(1_500),
            average_rain: Duration::from_secs(210),
            shortest_rain: Duration::from_secs(120),
            shortest_dry: Duration::from_secs(60),
        }
    }
}

/// Rain drawn on a grid of the race clock, as it was before the phases of
/// [`RandomRain`]: every slot has a chance of rain while it is dry and
/// nothing is coming. Only for runs begun when it was; never from a race
/// profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RainGrid {
    /// How often on the race clock it may begin to rain; above 0.
    pub every: Duration,
    /// The chance of rain at each slot, in percent.
    pub chance: f64,
    /// How long a phase lasts at least and at most.
    pub shortest: Duration,
    pub longest: Duration,
}

/// The rain rules of races and practice, from the race profile.
#[derive(Debug, Clone, PartialEq)]
pub struct RainRules {
    /// `None` for rain only when race control calls it.
    pub random: Option<RandomRain>,
    /// Rain on a grid instead of `random`, for a run begun when it was
    /// drawn so; never from a race profile.
    pub grid: Option<RainGrid>,
    /// How long before rain begins or ends it is announced; zero: not at
    /// all. No phase drawn is shorter, so that a warning always comes in
    /// full.
    pub warning: Duration,
    /// Where the draws come from: the service draws it for every run and
    /// keeps it in the journal. Not part of the race profile.
    pub seed: u64,
}

impl Default for RainRules {
    fn default() -> Self {
        Self {
            random: Some(RandomRain::default()),
            grid: None,
            warning: Duration::from_secs(30),
            seed: 0,
        }
    }
}

impl RainRules {
    /// These rules with a seed of their own for `part`, e.g. a heat of a
    /// race in heats.
    pub fn for_part(&self, part: u64) -> Self {
        Self {
            seed: mix(self.seed ^ part.wrapping_mul(0xA24B_AED4_963E_E407)),
            ..self.clone()
        }
    }
}

/// What the weather did, at `clock` on the race clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherEvent {
    pub clock: Duration,
    pub kind: WeatherChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherChange {
    /// Rain (`rain`) or dry weather comes at `at` on the race clock.
    Warning { rain: bool, at: Duration },
    /// Rain began (`rain`) or ended.
    Changed { rain: bool },
}

/// The weather of one race (or heat, or practice).
#[derive(Debug, Clone)]
pub struct Weather {
    rules: RainRules,
    wet: bool,
    /// The change coming, and when.
    pending: Option<(bool, Duration)>,
    /// When the weather turns next by the draw, not announced yet or, with
    /// rain coming, when that rain ends. `None` while only race control
    /// turns it.
    turns_at: Option<Duration>,
    /// The draw that is next, from 1: the slot of a grid, else the phase.
    next_draw: u64,
    /// How far the weather has been worked out.
    clock: Duration,
}

impl Weather {
    /// Dry weather at the start.
    pub fn new(rules: RainRules) -> Self {
        let mut weather = Self {
            rules,
            wet: false,
            pending: None,
            turns_at: None,
            next_draw: 1,
            clock: Duration::ZERO,
        };
        // It may rain as soon as it can be warned of.
        weather.turns_at = weather.dry_until(Duration::ZERO, Duration::ZERO);
        weather
    }

    /// Whether it rains.
    pub fn wet(&self) -> bool {
        self.wet
    }

    /// The change coming: rain or dry weather, and when on the race clock.
    pub fn pending(&self) -> Option<(bool, Duration)> {
        self.pending
    }

    /// Works the weather out up to `clock` on the race clock. Returns what
    /// happened since the last call, in order.
    pub fn advance(&mut self, clock: Duration) -> Vec<WeatherEvent> {
        let mut events = Vec::new();
        while let Some((at, step)) = self.next_step().filter(|(at, _)| *at <= clock) {
            let at = at.max(self.clock);
            self.clock = at;
            match step {
                Step::Change(rain) => {
                    self.wet = rain;
                    self.pending = None;
                    if !rain {
                        self.turns_at = self.dry_after_rain(at);
                    }
                    events.push(WeatherEvent {
                        clock: at,
                        kind: WeatherChange::Changed { rain },
                    });
                }
                Step::Announce(turn) => {
                    // The rain coming has its end from now on.
                    self.turns_at = if self.wet {
                        None
                    } else {
                        self.rain_until(turn)
                    };
                    self.warn(!self.wet, turn, at, &mut events);
                }
                Step::Slot(grid) => self.draw_slot(grid, at, &mut events),
            }
        }
        self.clock = self.clock.max(clock);
        events
    }

    /// Race control calls rain (`rain`) or dry weather at `clock`: it
    /// comes after the warning time, and lasts until race control ends it.
    /// Calling what it is now calls off a change coming; dry weather then
    /// lasts at least as long as after rain.
    pub fn call(&mut self, rain: bool, clock: Duration) -> Vec<WeatherEvent> {
        let mut events = self.advance(clock);
        if rain == self.wet {
            let called_off = self.pending.take().is_some();
            if rain {
                self.turns_at = None;
            } else if called_off {
                self.turns_at = self.dry_after_rain(clock);
            }
            return events;
        }
        self.turns_at = None;
        if self.pending.is_some_and(|(coming, _)| coming == rain) {
            return events;
        }
        let at = clock + self.rules.warning;
        self.warn(rain, at, clock, &mut events);
        events.extend(self.advance(clock));
        events
    }

    /// A change to `rain` comes at `at`, warned of at `now`.
    fn warn(&mut self, rain: bool, at: Duration, now: Duration, events: &mut Vec<WeatherEvent>) {
        self.pending = Some((rain, at));
        if at > now {
            events.push(WeatherEvent {
                clock: now,
                kind: WeatherChange::Warning { rain, at },
            });
        }
    }

    /// Until when a dry phase from `from` lasts that is drawn to last at
    /// least `shortest`; `None` without rain at random.
    fn dry_until(&mut self, from: Duration, shortest: Duration) -> Option<Duration> {
        let random = self.phases()?;
        Some(from + self.draw_phase(shortest, random.average_dry))
    }

    fn dry_after_rain(&mut self, from: Duration) -> Option<Duration> {
        let random = self.phases()?;
        self.dry_until(from, random.shortest_dry)
    }

    /// Until when rain from `from` lasts.
    fn rain_until(&mut self, from: Duration) -> Option<Duration> {
        let random = self.phases()?;
        Some(from + self.draw_phase(random.shortest_rain, random.average_rain))
    }

    /// The rules of rain at random by phases, unless it is on a grid.
    fn phases(&self) -> Option<RandomRain> {
        self.rules.random.filter(|_| self.rules.grid.is_none())
    }

    /// The length of the next phase, `average` on average. It is at least
    /// `shortest` and the warning time; an average not above them is not
    /// reached: the phase then always lasts as long as they say.
    fn draw_phase(&mut self, shortest: Duration, average: Duration) -> Duration {
        let shortest = shortest.max(self.rules.warning).max(SHORTEST_PHASE);
        let rest = average.saturating_sub(shortest);
        let draw = unit(self.rules.seed, self.next_draw);
        self.next_draw += 1;
        whole_millis(shortest + rest.mul_f64(-(1.0 - draw).ln()))
    }

    /// The draw of the next slot of `grid` at `at`: rain may come while it
    /// is dry and nothing is coming.
    fn draw_slot(&mut self, grid: RainGrid, at: Duration, events: &mut Vec<WeatherEvent>) {
        let slot = self.next_draw;
        self.next_draw += 1;
        if self.wet || self.pending.is_some() {
            return;
        }
        let roll = unit(self.rules.seed, slot * 2);
        if roll * 100.0 >= grid.chance {
            return;
        }
        let spread = grid.longest.saturating_sub(grid.shortest);
        let length = grid.shortest + spread.mul_f64(unit(self.rules.seed, slot * 2 + 1));
        let begins = at + self.rules.warning;
        self.turns_at = Some(begins + whole_millis(length));
        self.warn(true, begins, at, events);
    }

    /// What comes next, and when: a change coming first, then the warning
    /// of the turn drawn, then the next slot of a grid.
    fn next_step(&self) -> Option<(Duration, Step)> {
        let change = self.pending.map(|(rain, at)| (at, Step::Change(rain)));
        let turn = self
            .turns_at
            .filter(|_| self.pending.is_none())
            .map(|at| (at.saturating_sub(self.rules.warning), Step::Announce(at)));
        let slot = self
            .rules
            .grid
            .filter(|grid| !grid.every.is_zero())
            .and_then(|grid| {
                let slot = u32::try_from(self.next_draw).ok()?;
                Some((grid.every.checked_mul(slot)?, Step::Slot(grid)))
            });
        [change, turn, slot]
            .into_iter()
            .flatten()
            .min_by_key(|(at, _)| *at)
    }
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Change(bool),
    /// The turn drawn for this time is announced.
    Announce(Duration),
    Slot(RainGrid),
}

/// `length` in whole milliseconds, as the journal keeps times.
fn whole_millis(length: Duration) -> Duration {
    Duration::from_millis(length.as_millis() as u64)
}

/// SplitMix64's finaliser.
fn mix(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

/// The `index`th number of `seed`, from 0 to below 1.
fn unit(seed: u64, index: u64) -> f64 {
    let bits = mix(seed ^ mix(index));
    (bits >> 11) as f64 / (1u64 << 53) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn manual() -> RainRules {
        RainRules {
            random: None,
            grid: None,
            warning: s(30),
            seed: 1,
        }
    }

    /// Rain at random with these times in seconds, warned of 30 s before.
    fn random(dry: u64, rain: u64, shortest_rain: u64, shortest_dry: u64, seed: u64) -> RainRules {
        RainRules {
            random: Some(RandomRain {
                average_dry: s(dry),
                average_rain: s(rain),
                shortest_rain: s(shortest_rain),
                shortest_dry: s(shortest_dry),
            }),
            seed,
            ..manual()
        }
    }

    /// Rain on the grid of before: at every slot.
    fn grid(seed: u64) -> RainRules {
        RainRules {
            grid: Some(RainGrid {
                every: s(300),
                chance: 100.0,
                shortest: s(120),
                longest: s(300),
            }),
            seed,
            ..RainRules::default()
        }
    }

    fn warning(clock: u64, rain: bool, at: u64) -> WeatherEvent {
        WeatherEvent {
            clock: s(clock),
            kind: WeatherChange::Warning { rain, at: s(at) },
        }
    }

    fn changed(clock: u64, rain: bool) -> WeatherEvent {
        WeatherEvent {
            clock: s(clock),
            kind: WeatherChange::Changed { rain },
        }
    }

    /// When the weather changed up to `until`, in turn to rain and to dry.
    fn changes(rules: RainRules, until: Duration) -> Vec<Duration> {
        let mut rain = false;
        Weather::new(rules)
            .advance(until)
            .iter()
            .filter(|event| matches!(event.kind, WeatherChange::Changed { .. }))
            .map(|event| {
                rain = !rain;
                assert_eq!(event.kind, WeatherChange::Changed { rain });
                event.clock
            })
            .collect()
    }

    /// The lengths of the dry phases after rain and of the phases of rain
    /// up to `until`, in seconds.
    fn phases(rules: RainRules, until: Duration) -> (Vec<f64>, Vec<f64>) {
        let changes = changes(rules, until);
        let length = |[from, to]: &[Duration; 2]| (*to - *from).as_secs_f64();
        (
            changes[1..].as_chunks().0.iter().map(length).collect(),
            changes.as_chunks().0.iter().map(length).collect(),
        )
    }

    fn average(values: &[f64]) -> f64 {
        values.iter().sum::<f64>() / values.len() as f64
    }

    fn least(values: &[f64]) -> f64 {
        values.iter().copied().fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn race_control_calls_rain_after_the_warning() {
        let mut weather = Weather::new(manual());
        assert!(!weather.wet());
        assert_eq!(weather.call(true, s(60)), [warning(60, true, 90)]);
        assert_eq!(weather.pending(), Some((true, s(90))));
        assert_eq!(weather.advance(s(89)), []);
        assert!(!weather.wet());
        assert_eq!(weather.advance(s(100)), [changed(90, true)]);
        assert!(weather.wet());
        // It rains until race control ends it.
        assert_eq!(weather.advance(s(10_000)), []);
        assert_eq!(
            weather.call(false, s(10_000)),
            [warning(10_000, false, 10_030)]
        );
        assert_eq!(weather.advance(s(10_030)), [changed(10_030, false)]);
        assert_eq!(weather.advance(s(100_000)), []);
    }

    #[test]
    fn calling_the_weather_it_is_calls_off_a_change() {
        let mut weather = Weather::new(manual());
        weather.call(true, s(60));
        assert_eq!(weather.call(false, s(70)), []);
        assert_eq!(weather.pending(), None);
        assert_eq!(weather.advance(s(200)), []);
        assert!(!weather.wet());
        // Calling the change coming again changes nothing.
        weather.call(true, s(200));
        assert_eq!(weather.call(true, s(210)), []);
        assert_eq!(weather.pending(), Some((true, s(230))));
    }

    #[test]
    fn without_a_warning_time_the_change_comes_at_once() {
        let mut weather = Weather::new(RainRules {
            warning: Duration::ZERO,
            ..manual()
        });
        assert_eq!(weather.call(true, s(5)), [changed(5, true)]);
        assert!(weather.wet());
    }

    #[test]
    fn rain_drawn_is_warned_of_as_it_begins_and_ends() {
        for seed in 0..200 {
            let events = Weather::new(random(300, 90, 60, 60, seed)).advance(s(3_000));
            for pair in events.as_chunks::<2>().0 {
                let WeatherChange::Warning { rain, at } = pair[0].kind else {
                    panic!("{pair:?}");
                };
                assert_eq!(pair[1].kind, WeatherChange::Changed { rain });
                assert_eq!(pair[1].clock, at);
                assert_eq!(pair[0].clock + s(30), at);
            }
        }
    }

    #[test]
    fn phases_last_their_average_and_never_less_than_their_shortest_time() {
        let (dry, rain) = phases(random(1_200, 180, 60, 90, 11), s(20_000_000));
        assert!(rain.len() > 10_000);
        assert!((average(&dry) - 1_200.0).abs() < 40.0, "{}", average(&dry));
        assert!((average(&rain) - 180.0).abs() < 5.0, "{}", average(&rain));
        assert!((90.0..91.0).contains(&least(&dry)), "{}", least(&dry));
        assert!((60.0..61.0).contains(&least(&rain)), "{}", least(&rain));
        // Long phases come too: about one rest in twenty is three times
        // the average rest.
        let long = rain.iter().filter(|&&length| length > 60.0 + 360.0);
        let share = long.count() as f64 / rain.len() as f64;
        assert!((0.04..0.06).contains(&share), "{share}");
    }

    #[test]
    fn as_many_runs_have_rain_as_the_averages_say() {
        // The shortest dry time does not hold at the start: 1200 s on
        // average, at least the warning's 30 s.
        let runs = 20_000;
        let first: Vec<Duration> = (0..runs)
            .map(|seed| changes(random(1_200, 180, 60, 600, seed), s(60_000))[0])
            .collect();
        assert!(first.iter().all(|&at| at >= s(30)));
        assert!(first.iter().any(|&at| at < s(33)));
        for (minutes, share) in [(5, 0.206), (10, 0.386), (15, 0.525), (30, 0.780)] {
            let rained = first.iter().filter(|&&at| at < s(minutes * 60)).count();
            let rained = rained as f64 / runs as f64;
            assert!((rained - share).abs() < 0.012, "{minutes} min: {rained}");
        }
    }

    #[test]
    fn rain_begins_at_no_time_more_than_at_another() {
        // The seconds of the minute in which it begins, by tenths of a
        // minute.
        let mut tenths = [0_u32; 10];
        for seed in 0..500 {
            let changes = changes(random(600, 120, 30, 30, seed), s(36_000));
            for at in changes.iter().step_by(2) {
                tenths[(at.as_millis() % 60_000 / 6_000) as usize] += 1;
            }
        }
        let all: u32 = tenths.iter().sum();
        assert!(all > 20_000);
        for count in tenths {
            let share = f64::from(count) / f64::from(all);
            assert!((0.092..0.108).contains(&share), "{tenths:?}");
        }
    }

    #[test]
    fn no_phase_is_shorter_than_its_warning() {
        // Shortest times of 5 s, warned of 30 s before.
        let (dry, rain) = phases(random(120, 60, 5, 5, 3), s(500_000));
        assert!(least(&dry) >= 30.0 && least(&rain) >= 30.0);
        assert!((average(&dry) - 120.0).abs() < 8.0);
        assert!((average(&rain) - 60.0).abs() < 4.0);
    }

    #[test]
    fn without_a_warning_time_rain_drawn_comes_unannounced() {
        let rules = RainRules {
            warning: Duration::ZERO,
            ..random(300, 60, 10, 10, 5)
        };
        let mut weather = Weather::new(rules);
        for second in 0..10_000 {
            for event in weather.advance(s(second)) {
                assert!(matches!(event.kind, WeatherChange::Changed { .. }));
            }
            assert_eq!(weather.pending(), None);
        }
    }

    #[test]
    fn an_average_not_above_the_shortest_time_gives_that_time_always() {
        for average in [60, 20, 0] {
            let (dry, rain) = phases(random(average, average, 60, 60, 3), s(5_000));
            assert!(rain.len() > 30);
            assert!(dry.iter().chain(&rain).all(|&length| length == 60.0));
        }
        // Even without any length the weather does not flicker.
        let nothing = RainRules {
            warning: Duration::ZERO,
            ..random(0, 0, 0, 0, 3)
        };
        assert_eq!(changes(nothing, s(10)).len(), 10);
    }

    #[test]
    fn the_weather_is_the_same_however_often_it_is_worked_out() {
        for rules in [grid as fn(u64) -> RainRules, |seed| {
            random(300, 120, 60, 60, seed)
        }] {
            let all = Weather::new(rules(42)).advance(s(5_000));
            let mut often = Weather::new(rules(42));
            let mut steps = Vec::new();
            for second in 0..=5_000 {
                steps.extend(often.advance(s(second)));
            }
            assert_eq!(all, steps);
            assert!(all.len() > 4);
            // Another seed, another weather.
            assert_ne!(all, Weather::new(rules(43)).advance(s(5_000)));
        }
    }

    #[test]
    fn race_control_goes_before_the_rain_drawn() {
        for seed in 0..100 {
            let rules = random(300, 120, 60, 200, seed);
            let first = changes(rules.clone(), s(100_000));
            let (begins, ends) = (first[0], first[1]);
            // Rain drawn and called again lasts until race control ends it.
            for at in [begins - s(1), begins + s(1), ends - s(1)] {
                let mut weather = Weather::new(rules.clone());
                weather.advance(at);
                assert_eq!(weather.call(true, at), []);
                weather.advance(s(200_000));
                assert!(weather.wet());
                assert_eq!(weather.pending(), None);
                // After that it rains at random again.
                weather.call(false, s(200_000));
                assert_eq!(weather.advance(s(200_030)), [changed(200_030, false)]);
                assert_eq!(weather.advance(s(200_199)), []);
                assert!(!weather.advance(s(210_000)).is_empty());
            }
            // Dry weather called as rain comes calls it off, for at least
            // the shortest dry time.
            let mut weather = Weather::new(rules.clone());
            weather.advance(begins - s(1));
            assert_eq!(weather.call(false, begins - s(1)), []);
            assert_eq!(weather.pending(), None);
            assert_eq!(weather.advance(begins + s(168)), []);
            assert!(!weather.wet());
            assert!(!weather.advance(begins + s(10_000)).is_empty());
            // Dry weather called while it is dry anyway changes nothing.
            let mut weather = Weather::new(rules);
            assert_eq!(weather.call(false, Duration::ZERO), []);
            let changes: Vec<_> = weather
                .advance(begins)
                .iter()
                .map(|event| event.clock)
                .collect();
            assert_eq!(changes, [begins - s(30), begins]);
        }
    }

    #[test]
    fn heats_get_seeds_of_their_own() {
        let rules = random(300, 120, 60, 60, 5);
        assert_ne!(rules.for_part(0).seed, rules.for_part(1).seed);
        assert_eq!(rules.for_part(1).seed, rules.for_part(1).seed);
    }

    #[test]
    fn on_a_grid_without_a_chance_it_never_rains_by_itself() {
        let mut rules = grid(1);
        rules.grid.as_mut().unwrap().chance = 0.0;
        assert_eq!(Weather::new(rules).advance(s(100_000)), []);
    }

    #[test]
    fn on_a_grid_rain_comes_at_a_slot_with_its_warning_and_ends_warned_too() {
        let mut weather = Weather::new(grid(7));
        assert_eq!(weather.advance(s(299)), []);
        let events = weather.advance(s(300));
        assert_eq!(events, [warning(300, true, 330)]);
        let events = weather.advance(s(330));
        assert_eq!(events, [changed(330, true)]);
        let events = weather.advance(s(800));
        let [end_warning, dry] = events[..] else {
            panic!("{events:?}");
        };
        let WeatherChange::Warning { rain: false, at } = end_warning.kind else {
            panic!("{end_warning:?}");
        };
        assert_eq!(end_warning.clock + s(30), at);
        assert!(at >= s(330 + 120) && at <= s(330 + 300), "{at:?}");
        assert_eq!(
            dry,
            WeatherEvent {
                clock: at,
                kind: WeatherChange::Changed { rain: false }
            }
        );
        // No draw while it rained: the next comes at the next slot.
        assert!(!weather.wet());
    }

    #[test]
    fn on_a_grid_it_rains_as_it_did_when_runs_were_begun_so() {
        // What the version before drew from this seed.
        let mut rules = grid(42);
        rules.grid.as_mut().unwrap().chance = 20.0;
        let changes = changes(rules, s(6_000));
        let millis: Vec<_> = changes
            .iter()
            .filter(|at| **at > s(2_700))
            .map(|at| at.as_millis())
            .collect();
        assert_eq!(
            millis,
            [
                2_730_000, 2_980_550, 3_930_000, 4_127_822, 4_830_000, 4_950_130, 5_730_000,
                5_864_671
            ]
        );
    }

    #[test]
    fn on_a_grid_race_control_makes_rain_drawn_last() {
        let mut weather = Weather::new(grid(7));
        weather.advance(s(330));
        assert!(weather.wet());
        weather.call(true, s(340));
        assert_eq!(weather.advance(s(3_000)), []);
        assert!(weather.wet());
    }
}
