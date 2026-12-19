//! Start lights. [`StartLights`] is the five-light countdown: five red
//! lights come on one per second, stay on for a random hold, and the
//! start is when they all go out. A green light then shows for a few
//! seconds.
//!
//! [`StartSequence`] times every [`StartMode`] (the five-light start through
//! [`StartLights`]), and [`lamps`] says what a start light of each
//! [`LightType`] shows for it.

use std::time::Duration;

use crate::Timestamp;

/// How many red lights there are.
pub const RED_LIGHTS: u8 = 5;
/// How far apart the red lights come on.
pub const LIGHT_INTERVAL: Duration = Duration::from_secs(1);
/// The shortest and longest wait between the last red light and the start.
pub const HOLD_MIN: Duration = Duration::from_millis(200);
pub const HOLD_MAX: Duration = Duration::from_millis(3_000);
/// How long the green light shows after the start.
pub const GREEN_FOR: Duration = Duration::from_secs(3);

/// How many steps the traffic light counts: red, then red and yellow
/// twice.
pub const TRAFFIC_LIGHT_STEPS: u8 = 3;
/// How long each step of the traffic light lasts.
pub const TRAFFIC_LIGHT_INTERVAL: Duration = Duration::from_secs(1);
/// How many ambers a drag tree has.
pub const DRAG_AMBERS: u8 = 3;
const ALL_AMBERS: u8 = (1 << DRAG_AMBERS) - 1;
/// How long each amber of the drag sportsman shows, the third until the
/// green.
pub const DRAG_SPORTSMAN_INTERVAL: Duration = Duration::from_millis(500);
/// How long the drag pro's ambers show before the green.
pub const DRAG_PRO_GREEN_AFTER: Duration = Duration::from_millis(400);
/// The shortest and longest time to get ready for a Le Mans start.
pub const LE_MANS_READY_MIN: Duration = Duration::from_secs(3);
pub const LE_MANS_READY_MAX: Duration = Duration::from_secs(8);

/// Which lights are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lights {
    /// Red lights on, from 0 to [`RED_LIGHTS`].
    pub red: u8,
    pub green: bool,
}

/// One countdown of the start lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartLights {
    begun: Timestamp,
    hold: Duration,
}

impl StartLights {
    /// A countdown that begins at `begun`, the first red light coming on
    /// at once. `hold` is the wait after the last red light, kept between
    /// [`HOLD_MIN`] and [`HOLD_MAX`].
    pub fn new(begun: Timestamp, hold: Duration) -> Self {
        Self {
            begun,
            hold: hold.clamp(HOLD_MIN, HOLD_MAX),
        }
    }

    /// A countdown whose hold lies `fraction` (0 to 1) of the way from
    /// [`HOLD_MIN`] to [`HOLD_MAX`], e.g. from a random number.
    pub fn with_hold_fraction(begun: Timestamp, fraction: f64) -> Self {
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self::new(begun, HOLD_MIN + (HOLD_MAX - HOLD_MIN).mul_f64(fraction))
    }

    /// When the lights go out: the start.
    pub fn go_at(&self) -> Timestamp {
        self.begun + LIGHT_INTERVAL * u32::from(RED_LIGHTS - 1) + self.hold
    }

    /// Whether the start has come at `now`.
    pub fn is_go(&self, now: Timestamp) -> bool {
        now >= self.go_at()
    }

    /// The lights at `now`: none before the countdown, the red ones that
    /// are on during it, green for [`GREEN_FOR`] after the start.
    pub fn lights(&self, now: Timestamp) -> Lights {
        let Some(elapsed) = now.since(self.begun) else {
            return Lights::default();
        };
        if self.is_go(now) {
            let green = now
                .since(self.go_at())
                .is_some_and(|since| since < GREEN_FOR);
            return Lights { red: 0, green };
        }
        let on = elapsed.as_millis() / LIGHT_INTERVAL.as_millis() + 1;
        Lights {
            red: on.min(u128::from(RED_LIGHTS)) as u8,
            green: false,
        }
    }
}

/// How a start is given: the countdown before the start and what the
/// lights show during it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StartMode {
    /// Five reds one per second, a random hold, lights out.
    F1,
    /// Red, red and yellow twice, one second each, then green.
    TrafficLight,
    /// A random hold, the three ambers one after the other, then green.
    DragSportsman,
    /// A random hold, the three ambers together, then green.
    DragPro,
    /// Green at once, when race control starts.
    RaceControl,
    /// A random time to get ready, dark, then green.
    LeMans,
}

/// What kind a start light is, which decides the start modes it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LightType {
    F1,
    TrafficLight,
    DragTree,
}

/// Where a start sequence is at a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Dark: before the sequence begins, during a drag hold or while
    /// the drivers get ready for a Le Mans start.
    Ready,
    /// Step `n` of the countdown, from 1 to [`StartMode::steps`]: the reds on
    /// (five-light start, staying at 5 during the hold), the traffic light's
    /// step or the amber that is lit (drag).
    Step(u8),
    /// The start came `since` ago.
    Go { since: Duration },
}

/// Which lamps of a start light are on. `Default` is all dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lamps {
    /// The red lamps on, bit `n` for the `n`th red (from 0). A traffic
    /// light and a drag tree have one red, bit 0.
    pub red: u8,
    /// The single yellow of a five-light start light or a traffic light.
    pub yellow: bool,
    /// The drag tree's ambers on, bit `n` for the `n`th amber (from 0).
    pub ambers: u8,
    pub green: bool,
}

/// One countdown of any start mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartSequence {
    mode: StartMode,
    begun: Timestamp,
    wait: Duration,
}

impl StartMode {
    /// How many countdown steps the mode has, each with a tone: 5 reds,
    /// the traffic light's 3, the 3 ambers of the drag sportsman, the
    /// pro's one, none for race control and Le Mans.
    pub fn steps(self) -> u8 {
        match self {
            StartMode::F1 => RED_LIGHTS,
            StartMode::TrafficLight => TRAFFIC_LIGHT_STEPS,
            StartMode::DragSportsman => DRAG_AMBERS,
            StartMode::DragPro => 1,
            StartMode::RaceControl | StartMode::LeMans => 0,
        }
    }

    /// The shortest and longest random wait of the mode: the hold of the
    /// five-light start and drag, the time to get ready for Le Mans; none for
    /// the others.
    fn wait_bounds(self) -> Option<(Duration, Duration)> {
        match self {
            StartMode::F1 | StartMode::DragSportsman | StartMode::DragPro => {
                Some((HOLD_MIN, HOLD_MAX))
            }
            StartMode::LeMans => Some((LE_MANS_READY_MIN, LE_MANS_READY_MAX)),
            StartMode::TrafficLight | StartMode::RaceControl => None,
        }
    }

    /// Whether only the green of the start shows, on every light type.
    fn green_only(self) -> bool {
        matches!(self, StartMode::RaceControl | StartMode::LeMans)
    }
}

impl LightType {
    /// Whether a light of this type shows `mode`: its own modes (a drag
    /// tree both drag modes), and race control and Le Mans on every
    /// type, as green only.
    pub fn shows(self, mode: StartMode) -> bool {
        mode.green_only()
            || matches!(
                (self, mode),
                (LightType::F1, StartMode::F1)
                    | (LightType::TrafficLight, StartMode::TrafficLight)
                    | (
                        LightType::DragTree,
                        StartMode::DragSportsman | StartMode::DragPro
                    )
            )
    }
}

impl Lamps {
    /// Whether red lamp `n` (from 0) is lit.
    pub fn red_on(self, n: u8) -> bool {
        n < 8 && self.red & (1 << n) != 0
    }
}

impl StartSequence {
    /// A sequence of `mode` that begins at `begun`. Its random wait (the hold
    /// of the five-light start and drag, the time to get ready for Le Mans)
    /// lies `fraction` (0 to 1) of the way between its bounds, e.g. from a
    /// random number; the other modes have none.
    pub fn new(mode: StartMode, begun: Timestamp, fraction: f64) -> Self {
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let wait = mode.wait_bounds().map_or(Duration::ZERO, |(min, max)| {
            min + (max - min).mul_f64(fraction)
        });
        Self { mode, begun, wait }
    }

    /// A sequence of `mode` that begins at `begun` with the random wait
    /// `wait`, kept within the mode's bounds (none for modes without).
    pub fn with_wait(mode: StartMode, begun: Timestamp, wait: Duration) -> Self {
        let wait = mode
            .wait_bounds()
            .map_or(Duration::ZERO, |(min, max)| wait.clamp(min, max));
        Self { mode, begun, wait }
    }

    pub fn mode(&self) -> StartMode {
        self.mode
    }

    /// When the start is: the lights go out (five-light start) or turn
    /// green.
    pub fn go_at(&self) -> Timestamp {
        match self.mode {
            StartMode::F1 => StartLights::new(self.begun, self.wait).go_at(),
            StartMode::TrafficLight => {
                self.begun + TRAFFIC_LIGHT_INTERVAL * u32::from(TRAFFIC_LIGHT_STEPS)
            }
            StartMode::DragSportsman => {
                self.begun + self.wait + DRAG_SPORTSMAN_INTERVAL * u32::from(DRAG_AMBERS)
            }
            StartMode::DragPro => self.begun + self.wait + DRAG_PRO_GREEN_AFTER,
            StartMode::RaceControl | StartMode::LeMans => self.begun + self.wait,
        }
    }

    /// Whether the start has come at `now`.
    pub fn is_go(&self, now: Timestamp) -> bool {
        now >= self.go_at()
    }

    /// Where the sequence is at `now`.
    pub fn phase(&self, now: Timestamp) -> Phase {
        if let Some(since) = now.since(self.go_at()) {
            return Phase::Go { since };
        }
        let Some(elapsed) = now.since(self.begun) else {
            return Phase::Ready;
        };
        let step = |elapsed: Duration, interval: Duration, steps: u8| {
            let n = elapsed.as_millis() / interval.as_millis() + 1;
            Phase::Step(n.min(u128::from(steps)) as u8)
        };
        match self.mode {
            StartMode::F1 => step(elapsed, LIGHT_INTERVAL, RED_LIGHTS),
            StartMode::TrafficLight => step(elapsed, TRAFFIC_LIGHT_INTERVAL, TRAFFIC_LIGHT_STEPS),
            StartMode::DragSportsman | StartMode::DragPro => match elapsed.checked_sub(self.wait) {
                None => Phase::Ready,
                Some(_) if self.mode == StartMode::DragPro => Phase::Step(1),
                Some(lit) => step(lit, DRAG_SPORTSMAN_INTERVAL, DRAG_AMBERS),
            },
            StartMode::RaceControl | StartMode::LeMans => Phase::Ready,
        }
    }

    /// What a start light of `light_type` shows at `now`, see [`lamps`].
    pub fn lamps(
        &self,
        light_type: LightType,
        now: Timestamp,
        pause: bool,
        false_start: bool,
    ) -> Lamps {
        lamps(
            light_type,
            self.mode,
            Some(self.phase(now)),
            pause,
            false_start,
        )
    }
}

/// What a start light of `light_type` shows for `mode` in `phase`
/// (`None` when no sequence runs), with the pause lamps during a
/// `pause` and the drag tree's red after a `false_start`.
///
/// - A light that cannot show `mode` stays dark, but shows the pause.
/// - Race control and Le Mans show only green, on every light.
/// - Green shows for [`GREEN_FOR`] after the start.
/// - A pause lights the yellow of a five-light start light or a traffic light
///   and all three ambers of a drag tree.
/// - A false start lights the red of a drag tree in a drag mode.
pub fn lamps(
    light_type: LightType,
    mode: StartMode,
    phase: Option<Phase>,
    pause: bool,
    false_start: bool,
) -> Lamps {
    let mut lamps = Lamps::default();
    if light_type.shows(mode) {
        match phase {
            Some(Phase::Go { since }) => lamps.green = since < GREEN_FOR,
            Some(Phase::Step(n)) if !mode.green_only() => match mode {
                StartMode::F1 => lamps.red = ((1u16 << n.min(RED_LIGHTS)) - 1) as u8,
                StartMode::TrafficLight => {
                    lamps.red = 1;
                    lamps.yellow = n > 1;
                }
                StartMode::DragSportsman => {
                    lamps.ambers = 1 << (n.clamp(1, DRAG_AMBERS) - 1);
                }
                _ => lamps.ambers = ALL_AMBERS,
            },
            _ => {}
        }
        if false_start && light_type == LightType::DragTree && !mode.green_only() {
            lamps.red = 1;
        }
    }
    if pause {
        match light_type {
            LightType::F1 | LightType::TrafficLight => lamps.yellow = true,
            LightType::DragTree => lamps.ambers = ALL_AMBERS,
        }
    }
    lamps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn red(lights: &StartLights, millis: u64) -> u8 {
        lights.lights(at(millis)).red
    }

    #[test]
    fn the_red_lights_come_on_one_per_second() {
        let lights = StartLights::new(at(10_000), Duration::from_secs(1));
        assert_eq!(red(&lights, 9_999), 0);
        assert_eq!(red(&lights, 10_000), 1);
        assert_eq!(red(&lights, 10_999), 1);
        assert_eq!(red(&lights, 11_000), 2);
        assert_eq!(red(&lights, 12_000), 3);
        assert_eq!(red(&lights, 13_000), 4);
        assert_eq!(red(&lights, 14_000), 5);
    }

    #[test]
    fn all_five_stay_on_for_the_hold_then_go_out() {
        let lights = StartLights::new(at(0), Duration::from_millis(1_500));
        assert_eq!(lights.go_at(), at(5_500));
        assert_eq!(red(&lights, 5_499), 5);
        assert!(!lights.is_go(at(5_499)));
        assert!(lights.is_go(at(5_500)));
        assert_eq!(
            lights.lights(at(5_500)),
            Lights {
                red: 0,
                green: true
            }
        );
    }

    #[test]
    fn green_shows_for_a_few_seconds_after_the_start() {
        let lights = StartLights::new(at(0), Duration::from_secs(1));
        assert!(lights.lights(at(5_000 + 2_999)).green);
        assert_eq!(lights.lights(at(8_000)), Lights::default());
    }

    #[test]
    fn the_hold_stays_within_its_bounds() {
        let short = StartLights::new(at(0), Duration::ZERO);
        assert_eq!(short.go_at(), at(4_000) + HOLD_MIN);
        let long = StartLights::new(at(0), Duration::from_secs(60));
        assert_eq!(long.go_at(), at(4_000) + HOLD_MAX);
    }

    #[test]
    fn a_fraction_picks_the_hold_between_its_bounds() {
        let go = |fraction| StartLights::with_hold_fraction(at(0), fraction).go_at();
        assert_eq!(go(0.0), at(4_200));
        assert_eq!(go(1.0), at(7_000));
        assert_eq!(go(0.5), at(5_600));
        assert_eq!(go(-1.0), at(4_200));
        assert_eq!(go(f64::NAN), at(4_200));
    }

    // Start sequences of every mode.

    const ALL_MODES: [StartMode; 6] = [
        StartMode::F1,
        StartMode::TrafficLight,
        StartMode::DragSportsman,
        StartMode::DragPro,
        StartMode::RaceControl,
        StartMode::LeMans,
    ];
    const ALL_TYPES: [LightType; 3] = [LightType::F1, LightType::TrafficLight, LightType::DragTree];

    fn sequence(mode: StartMode, begun: u64, wait: u64) -> StartSequence {
        StartSequence::with_wait(mode, at(begun), Duration::from_millis(wait))
    }

    fn phase(sequence: &StartSequence, millis: u64) -> Phase {
        sequence.phase(at(millis))
    }

    fn go(millis: u64) -> Phase {
        Phase::Go {
            since: Duration::from_millis(millis),
        }
    }

    #[test]
    fn every_light_type_shows_its_own_modes_and_the_green_only_ones() {
        use LightType as L;
        use StartMode as M;
        let shown = |light: L| {
            ALL_MODES
                .into_iter()
                .filter(|mode| light.shows(*mode))
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(L::F1), [M::F1, M::RaceControl, M::LeMans]);
        assert_eq!(
            shown(L::TrafficLight),
            [M::TrafficLight, M::RaceControl, M::LeMans]
        );
        assert_eq!(
            shown(L::DragTree),
            [M::DragSportsman, M::DragPro, M::RaceControl, M::LeMans]
        );
    }

    #[test]
    fn each_mode_has_its_countdown_steps_for_the_tones() {
        let steps = ALL_MODES.map(StartMode::steps);
        assert_eq!(steps, [5, 3, 3, 1, 0, 0]);
    }

    #[test]
    fn the_f1_sequence_is_the_f1_start_lights() {
        for fraction in [0.0, 0.3, 0.5, 1.0, -1.0, f64::NAN] {
            let sequence = StartSequence::new(StartMode::F1, at(1_000), fraction);
            let lights = StartLights::with_hold_fraction(at(1_000), fraction);
            assert_eq!(sequence.go_at(), lights.go_at());
            for millis in (0..12_000).step_by(100) {
                let expected = match lights.lights(at(millis)) {
                    _ if millis < 1_000 => Phase::Ready,
                    Lights { red: 0, .. } => Phase::Go {
                        since: at(millis).since(lights.go_at()).unwrap(),
                    },
                    Lights { red, .. } => Phase::Step(red),
                };
                assert_eq!(phase(&sequence, millis), expected, "at {millis}");
            }
        }
    }

    #[test]
    fn the_f1_sequence_keeps_the_hold_within_its_bounds() {
        assert_eq!(sequence(StartMode::F1, 0, 0).go_at(), at(4_200));
        assert_eq!(sequence(StartMode::F1, 0, 60_000).go_at(), at(7_000));
        let f1 = sequence(StartMode::F1, 0, 1_000);
        assert_eq!(phase(&f1, 3_999), Phase::Step(4));
        assert_eq!(phase(&f1, 4_000), Phase::Step(5));
        assert_eq!(phase(&f1, 4_999), Phase::Step(5));
        assert_eq!(phase(&f1, 5_000), go(0));
    }

    #[test]
    fn the_traffic_light_counts_three_seconds_without_a_hold() {
        for fraction in [0.0, 1.0] {
            let light = StartSequence::new(StartMode::TrafficLight, at(1_000), fraction);
            assert_eq!(light.go_at(), at(4_000));
            assert_eq!(phase(&light, 999), Phase::Ready);
            assert_eq!(phase(&light, 1_000), Phase::Step(1));
            assert_eq!(phase(&light, 1_999), Phase::Step(1));
            assert_eq!(phase(&light, 2_000), Phase::Step(2));
            assert_eq!(phase(&light, 2_999), Phase::Step(2));
            assert_eq!(phase(&light, 3_000), Phase::Step(3));
            assert_eq!(phase(&light, 3_999), Phase::Step(3));
            assert_eq!(phase(&light, 4_000), go(0));
        }
    }

    #[test]
    fn the_drag_sportsman_lights_the_ambers_one_after_the_other_after_a_hold() {
        let tree = sequence(StartMode::DragSportsman, 1_000, 1_000);
        assert_eq!(tree.go_at(), at(3_500));
        assert_eq!(phase(&tree, 1_000), Phase::Ready);
        assert_eq!(phase(&tree, 1_999), Phase::Ready);
        assert_eq!(phase(&tree, 2_000), Phase::Step(1));
        assert_eq!(phase(&tree, 2_499), Phase::Step(1));
        assert_eq!(phase(&tree, 2_500), Phase::Step(2));
        assert_eq!(phase(&tree, 2_999), Phase::Step(2));
        assert_eq!(phase(&tree, 3_000), Phase::Step(3));
        assert_eq!(phase(&tree, 3_499), Phase::Step(3));
        assert_eq!(phase(&tree, 3_500), go(0));
    }

    #[test]
    fn the_drag_pro_lights_all_ambers_at_once_after_a_hold() {
        let tree = sequence(StartMode::DragPro, 1_000, 1_000);
        assert_eq!(tree.go_at(), at(2_400));
        assert_eq!(phase(&tree, 1_999), Phase::Ready);
        assert_eq!(phase(&tree, 2_000), Phase::Step(1));
        assert_eq!(phase(&tree, 2_399), Phase::Step(1));
        assert_eq!(phase(&tree, 2_400), go(0));
    }

    #[test]
    fn the_drag_hold_lies_between_its_bounds_like_f1() {
        for (mode, after_hold) in [(StartMode::DragSportsman, 1_500), (StartMode::DragPro, 400)] {
            let go_at = |fraction| StartSequence::new(mode, at(0), fraction).go_at();
            assert_eq!(go_at(0.0), at(200 + after_hold));
            assert_eq!(go_at(0.5), at(1_600 + after_hold));
            assert_eq!(go_at(1.0), at(3_000 + after_hold));
            assert_eq!(go_at(2.0), at(3_000 + after_hold));
            assert_eq!(go_at(f64::NAN), at(200 + after_hold));
            assert_eq!(sequence(mode, 0, 0).go_at(), at(200 + after_hold));
            assert_eq!(sequence(mode, 0, 9_000).go_at(), at(3_000 + after_hold));
        }
    }

    #[test]
    fn le_mans_is_dark_for_three_to_eight_seconds_then_green() {
        let go_at = |fraction| StartSequence::new(StartMode::LeMans, at(0), fraction).go_at();
        assert_eq!(go_at(0.0), at(3_000));
        assert_eq!(go_at(0.5), at(5_500));
        assert_eq!(go_at(1.0), at(8_000));
        assert_eq!(go_at(-0.5), at(3_000));
        assert_eq!(sequence(StartMode::LeMans, 0, 0).go_at(), at(3_000));
        assert_eq!(sequence(StartMode::LeMans, 0, 60_000).go_at(), at(8_000));
        let le_mans = sequence(StartMode::LeMans, 1_000, 4_000);
        assert_eq!(phase(&le_mans, 1_000), Phase::Ready);
        assert_eq!(phase(&le_mans, 4_999), Phase::Ready);
        assert_eq!(phase(&le_mans, 5_000), go(0));
    }

    #[test]
    fn race_control_starts_at_once() {
        for fraction in [0.0, 1.0] {
            let start = StartSequence::new(StartMode::RaceControl, at(1_000), fraction);
            assert_eq!(start.go_at(), at(1_000));
            assert_eq!(phase(&start, 999), Phase::Ready);
            assert_eq!(phase(&start, 1_000), go(0));
            assert!(start.is_go(at(1_000)));
            assert!(!start.is_go(at(999)));
        }
    }

    #[test]
    fn a_sequence_knows_its_mode() {
        for mode in ALL_MODES {
            assert_eq!(StartSequence::new(mode, at(0), 0.5).mode(), mode);
        }
    }

    // Lamps.

    fn shown(light: LightType, mode: StartMode, phase: Phase) -> Lamps {
        lamps(light, mode, Some(phase), false, false)
    }

    fn reds(red: u8) -> Lamps {
        Lamps {
            red,
            ..Lamps::default()
        }
    }

    fn ambers(ambers: u8) -> Lamps {
        Lamps {
            ambers,
            ..Lamps::default()
        }
    }

    const GREEN: Lamps = Lamps {
        red: 0,
        yellow: false,
        ambers: 0,
        green: true,
    };

    #[test]
    fn an_f1_light_shows_the_reds_that_are_on() {
        use StartMode::F1;
        let f1 = |phase| shown(LightType::F1, F1, phase);
        assert_eq!(f1(Phase::Ready), Lamps::default());
        assert_eq!(f1(Phase::Step(1)), reds(0b1));
        assert_eq!(f1(Phase::Step(3)), reds(0b111));
        assert_eq!(f1(Phase::Step(5)), reds(0b11111));
        assert_eq!(f1(go(0)), GREEN);
    }

    #[test]
    fn an_f1_light_with_fewer_reds_keeps_its_last_one_on_until_the_start() {
        // Three reds wired: they show bits 0 to 2, so with four and five
        // reds on all three stay lit.
        let wired = |lamps: Lamps| (0..3).map(|n| lamps.red_on(n)).collect::<Vec<_>>();
        let f1 = |step| shown(LightType::F1, StartMode::F1, Phase::Step(step));
        assert_eq!(wired(f1(2)), [true, true, false]);
        assert_eq!(wired(f1(3)), [true, true, true]);
        assert_eq!(wired(f1(5)), [true, true, true]);
        assert!(!reds(0b1).red_on(8));
    }

    #[test]
    fn a_traffic_light_shows_red_then_red_and_yellow_then_green() {
        let light = |phase| shown(LightType::TrafficLight, StartMode::TrafficLight, phase);
        let red_yellow = Lamps {
            red: 1,
            yellow: true,
            ..Lamps::default()
        };
        assert_eq!(light(Phase::Ready), Lamps::default());
        assert_eq!(light(Phase::Step(1)), reds(1));
        assert_eq!(light(Phase::Step(2)), red_yellow);
        assert_eq!(light(Phase::Step(3)), red_yellow);
        assert_eq!(light(go(0)), GREEN);
    }

    #[test]
    fn a_drag_tree_shows_one_amber_at_a_time_or_all_three() {
        let sportsman = |phase| shown(LightType::DragTree, StartMode::DragSportsman, phase);
        assert_eq!(sportsman(Phase::Ready), Lamps::default());
        assert_eq!(sportsman(Phase::Step(1)), ambers(0b001));
        assert_eq!(sportsman(Phase::Step(2)), ambers(0b010));
        assert_eq!(sportsman(Phase::Step(3)), ambers(0b100));
        assert_eq!(sportsman(go(0)), GREEN);
        let pro = |phase| shown(LightType::DragTree, StartMode::DragPro, phase);
        assert_eq!(pro(Phase::Ready), Lamps::default());
        assert_eq!(pro(Phase::Step(1)), ambers(0b111));
        assert_eq!(pro(go(0)), GREEN);
    }

    #[test]
    fn green_shows_for_a_few_seconds_after_the_start_in_every_mode() {
        for light in ALL_TYPES {
            for mode in ALL_MODES.into_iter().filter(|mode| light.shows(*mode)) {
                let after = |millis| shown(light, mode, go(millis));
                assert_eq!(after(0), GREEN, "{light:?} {mode:?}");
                assert_eq!(after(2_999), GREEN, "{light:?} {mode:?}");
                assert_eq!(after(3_000), Lamps::default(), "{light:?} {mode:?}");
            }
        }
    }

    #[test]
    fn race_control_and_le_mans_show_green_only_on_every_light() {
        for light in ALL_TYPES {
            for mode in [StartMode::RaceControl, StartMode::LeMans] {
                assert_eq!(shown(light, mode, Phase::Ready), Lamps::default());
                assert_eq!(shown(light, mode, go(0)), GREEN);
            }
        }
    }

    #[test]
    fn a_light_that_cannot_show_the_mode_stays_dark() {
        for light in ALL_TYPES {
            for mode in ALL_MODES.into_iter().filter(|mode| !light.shows(*mode)) {
                for phase in [Phase::Ready, Phase::Step(1), Phase::Step(3), go(0)] {
                    assert_eq!(
                        lamps(light, mode, Some(phase), false, true),
                        Lamps::default(),
                        "{light:?} {mode:?} {phase:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_pause_shows_the_yellow_or_all_three_ambers_whatever_the_mode() {
        for mode in ALL_MODES {
            let paused = |light| lamps(light, mode, None, true, false);
            let yellow = Lamps {
                yellow: true,
                ..Lamps::default()
            };
            assert_eq!(paused(LightType::F1), yellow);
            assert_eq!(paused(LightType::TrafficLight), yellow);
            assert_eq!(paused(LightType::DragTree), ambers(0b111));
        }
    }

    #[test]
    fn no_sequence_and_no_pause_is_dark() {
        for light in ALL_TYPES {
            for mode in ALL_MODES {
                assert_eq!(lamps(light, mode, None, false, false), Lamps::default());
            }
        }
    }

    #[test]
    fn a_false_start_lights_the_drag_trees_red() {
        for mode in [StartMode::DragSportsman, StartMode::DragPro] {
            let tree = |phase| lamps(LightType::DragTree, mode, phase, false, true);
            assert_eq!(tree(None), reds(1));
            assert_eq!(tree(Some(Phase::Ready)), reds(1));
            assert_eq!(
                tree(Some(Phase::Step(1))),
                Lamps {
                    red: 1,
                    ..shown(LightType::DragTree, mode, Phase::Step(1))
                }
            );
        }
        // Other lights have no red for it, and green-only modes show none.
        assert_eq!(
            lamps(
                LightType::F1,
                StartMode::F1,
                Some(Phase::Step(2)),
                false,
                true
            ),
            reds(0b11)
        );
        assert_eq!(
            lamps(
                LightType::TrafficLight,
                StartMode::TrafficLight,
                None,
                false,
                true
            ),
            Lamps::default()
        );
        assert_eq!(
            lamps(LightType::DragTree, StartMode::LeMans, None, false, true),
            Lamps::default()
        );
    }

    #[test]
    fn a_sequence_gives_the_lamps_of_its_phase() {
        let tree = sequence(StartMode::DragSportsman, 0, 200);
        assert_eq!(
            tree.lamps(LightType::DragTree, at(700), false, false),
            ambers(0b010)
        );
        assert_eq!(
            tree.lamps(LightType::F1, at(700), false, false),
            Lamps::default()
        );
        assert_eq!(
            tree.lamps(LightType::DragTree, at(1_700), false, false),
            GREEN
        );
        assert_eq!(
            tree.lamps(LightType::F1, at(1_700), false, false),
            Lamps::default()
        );
    }
}
