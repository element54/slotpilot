//! Rain: phases of rain on the race clock, drawn at random by the race
//! profile or called by race control, each warned of beforehand.
//!
//! Rain is the same for the whole track. Every slot of the race profile's
//! interval (say every 5 minutes on the race clock) has a chance of rain
//! while it is dry and nothing is coming; a phase drawn begins after the
//! warning time and lasts a drawn length. Race control may call rain or
//! dry weather at any time, also after the warning time; a phase called
//! lasts until race control ends it.
//!
//! The draws come from a seed, one number per slot, so the weather is the
//! same whenever and however often [`Weather::advance`] is called: a
//! replay of a run with the same seed and calls of race control at the
//! same times has the same rain.

use std::time::Duration;

/// Rain drawn at random.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RandomRain {
    /// How often on the race clock it may begin to rain; above 0.
    pub every: Duration,
    /// The chance of rain at each slot, in percent.
    pub chance: f64,
    /// How long a phase lasts at least and at most.
    pub shortest: Duration,
    pub longest: Duration,
}

impl Default for RandomRain {
    fn default() -> Self {
        Self {
            every: Duration::from_secs(300),
            chance: 20.0,
            shortest: Duration::from_secs(120),
            longest: Duration::from_secs(300),
        }
    }
}

/// The rain rules of races and practice, from the race profile.
#[derive(Debug, Clone, PartialEq)]
pub struct RainRules {
    /// `None` for rain only when race control calls it.
    pub random: Option<RandomRain>,
    /// How long before rain begins or ends it is announced.
    pub warning: Duration,
    /// Where the draws come from: the service draws it for every run and
    /// keeps it in the journal. Not part of the race profile.
    pub seed: u64,
}

impl Default for RainRules {
    fn default() -> Self {
        Self {
            random: Some(RandomRain::default()),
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
    /// When a phase of rain drawn at random ends.
    planned_end: Option<Duration>,
    /// The slot whose draw is next, from 1.
    next_slot: u64,
    /// How far the weather has been worked out.
    clock: Duration,
}

impl Weather {
    /// Dry weather at the start.
    pub fn new(rules: RainRules) -> Self {
        Self {
            rules,
            wet: false,
            pending: None,
            planned_end: None,
            next_slot: 1,
            clock: Duration::ZERO,
        }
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
                        self.planned_end = None;
                    }
                    events.push(WeatherEvent {
                        clock: at,
                        kind: WeatherChange::Changed { rain },
                    });
                }
                Step::EndWarning(end) => {
                    self.planned_end = None;
                    self.warn(false, end, at, &mut events);
                }
                Step::Slot => self.draw(at, &mut events),
            }
        }
        self.clock = self.clock.max(clock);
        events
    }

    /// Race control calls rain (`rain`) or dry weather at `clock`: it
    /// comes after the warning time, and lasts until race control ends it.
    /// Calling what it is now calls off a change coming.
    pub fn call(&mut self, rain: bool, clock: Duration) -> Vec<WeatherEvent> {
        let mut events = self.advance(clock);
        self.planned_end = None;
        if rain == self.wet {
            self.pending = None;
            return events;
        }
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

    /// The draw of the next slot at `at`: rain may come while it is dry
    /// and nothing is coming.
    fn draw(&mut self, at: Duration, events: &mut Vec<WeatherEvent>) {
        let slot = self.next_slot;
        self.next_slot += 1;
        let Some(random) = self.rules.random else {
            return;
        };
        if self.wet || self.pending.is_some() {
            return;
        }
        let roll = unit(self.rules.seed, slot * 2);
        if roll * 100.0 >= random.chance {
            return;
        }
        let spread = random.longest.saturating_sub(random.shortest);
        let length = random.shortest + spread.mul_f64(unit(self.rules.seed, slot * 2 + 1));
        // Whole milliseconds, as the journal keeps times.
        let length = Duration::from_millis(length.as_millis() as u64);
        let begins = at + self.rules.warning;
        self.planned_end = Some(begins + length);
        self.warn(true, begins, at, events);
    }

    /// What comes next, and when: a change coming first, then the warning
    /// of the end of rain drawn, then the next slot.
    fn next_step(&self) -> Option<(Duration, Step)> {
        let change = self.pending.map(|(rain, at)| (at, Step::Change(rain)));
        let end = self
            .planned_end
            .filter(|_| self.wet && self.pending.is_none())
            .map(|end| {
                (
                    end.saturating_sub(self.rules.warning),
                    Step::EndWarning(end),
                )
            });
        let slot = self
            .rules
            .random
            .filter(|random| !random.every.is_zero())
            .and_then(|random| {
                let slot = u32::try_from(self.next_slot).ok()?;
                Some((random.every.checked_mul(slot)?, Step::Slot))
            });
        [change, end, slot]
            .into_iter()
            .flatten()
            .min_by_key(|(at, _)| *at)
    }
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Change(bool),
    EndWarning(Duration),
    Slot,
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
            warning: s(30),
            seed: 1,
        }
    }

    fn always(seed: u64) -> RainRules {
        RainRules {
            random: Some(RandomRain {
                every: s(300),
                chance: 100.0,
                shortest: s(120),
                longest: s(300),
            }),
            warning: s(30),
            seed,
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
    fn without_a_chance_it_never_rains_by_itself() {
        let mut weather = Weather::new(RainRules {
            random: Some(RandomRain {
                chance: 0.0,
                ..RandomRain::default()
            }),
            ..manual()
        });
        assert_eq!(weather.advance(s(100_000)), []);
    }

    #[test]
    fn rain_drawn_comes_at_a_slot_with_its_warning_and_ends_warned_too() {
        let mut weather = Weather::new(always(7));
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
    fn the_weather_is_the_same_however_often_it_is_worked_out() {
        let mut once = Weather::new(always(42));
        let all = once.advance(s(5_000));
        let mut often = Weather::new(always(42));
        let mut steps = Vec::new();
        for second in 0..=5_000 {
            steps.extend(often.advance(s(second)));
        }
        assert_eq!(all, steps);
        assert!(all.len() > 4);
        // Another seed, another weather.
        let other = Weather::new(always(43)).advance(s(5_000));
        assert_ne!(all, other);
    }

    #[test]
    fn about_the_chance_of_slots_bring_rain() {
        let rules = RainRules {
            random: Some(RandomRain {
                every: s(10),
                chance: 20.0,
                shortest: s(1),
                longest: s(1),
            }),
            warning: Duration::ZERO,
            seed: 99,
        };
        let starts = Weather::new(rules)
            .advance(s(100_000))
            .iter()
            .filter(|event| event.kind == WeatherChange::Changed { rain: true })
            .count();
        // 10 000 slots, about every fifth bringing rain.
        assert!((1_700..2_300).contains(&starts), "{starts}");
    }

    #[test]
    fn race_control_makes_rain_drawn_last() {
        let mut weather = Weather::new(always(7));
        weather.advance(s(330));
        assert!(weather.wet());
        weather.call(true, s(340));
        assert_eq!(weather.advance(s(3_000)), []);
        assert!(weather.wet());
    }

    #[test]
    fn heats_get_seeds_of_their_own() {
        let rules = always(5);
        assert_ne!(rules.for_part(0).seed, rules.for_part(1).seed);
        assert_eq!(rules.for_part(1).seed, rules.for_part(1).seed);
    }
}
