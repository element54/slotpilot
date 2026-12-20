//! The Control Unit's start lights, as its status reports them (0 to 9),
//! and its start key.
//!
//! - 0: the cars drive (a race, or free driving).
//! - 1: the start key was pressed: every car stops and all five red lights
//!   are on. This is also the race interruption.
//! - 2 to 6: after a second press the countdown, 1 to 5 red lights, about
//!   one a second, on its own;
//! - 7: the lights are out (the start), then 0.
//! - 8, then 9: a false start; the Control Unit does not tell which car.
//!
//! [`Lamps`] turns the changes into what the service hears: red lights
//! coming on, lights out, a false start. [`Starter`] presses the start key
//! (`T2`) so the Control Unit does what the service wants of the cars, and
//! tells a press of the key at the track from its own: a countdown needs
//! two presses from 0 (one from 1), a pause one press while the cars
//! drive, and the cars it halted itself are released with a countdown,
//! the only way back to 0 known for sure.

use std::time::{Duration, Instant};

use slotpilot_cc::Drive;

/// What the start lights show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// 0: the cars drive.
    Running,
    /// 1: every car stopped, all reds on.
    Halted,
    /// 2 to 6: the countdown with this many reds on (1 to 5).
    Counting(u8),
    /// 7: the lights went out.
    Out,
    /// 8 or 9: a false start.
    FalseStart,
}

impl Phase {
    pub fn of(start: u8) -> Phase {
        match start {
            0 => Phase::Running,
            1 => Phase::Halted,
            2..=6 => Phase::Counting(start - 1),
            7 => Phase::Out,
            _ => Phase::FalseStart,
        }
    }
}

/// A change of the start lights the service hears of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightChange {
    /// This many red lights are on now, counting from 1.
    Red(u8),
    /// The lights went out: the start.
    Out,
    /// A car moved before the lights went out.
    FalseStart,
}

/// Follows the start lights from one status to the next.
#[derive(Debug, Default)]
pub struct Lamps {
    start: Option<u8>,
    /// The reds of the countdown under way, if one is.
    counting: Option<u8>,
}

impl Lamps {
    /// The start lights are at `start` now: what changed. The first value
    /// is only taken as it is.
    pub fn seen(&mut self, start: u8) -> Vec<LightChange> {
        let before = self.start.replace(start);
        if before == Some(start) {
            return Vec::new();
        }
        let first = before.is_none();
        let mut changes = Vec::new();
        match Phase::of(start) {
            Phase::Counting(red) => {
                let shown = self.counting.unwrap_or(0);
                if !first {
                    changes.extend((shown + 1..=red).map(LightChange::Red));
                }
                self.counting = Some(red.max(shown));
            }
            Phase::Out | Phase::Running => {
                if self.counting.take().is_some() && !first {
                    changes.push(LightChange::Out);
                }
            }
            Phase::FalseStart => {
                self.counting = None;
                if !first && !before.is_some_and(|before| before >= 8) {
                    changes.push(LightChange::FalseStart);
                }
            }
            Phase::Halted => self.counting = None,
        }
        changes
    }
}

/// How long a press of the start key may take to show in the status
/// before it is taken as lost: the Control Unit takes it late while it
/// sends data words to the cars.
pub const PRESS_WAIT: Duration = Duration::from_secs(3);

/// Presses the start key for what the service wants of the cars, and
/// tells presses at the track from its own.
#[derive(Debug)]
pub struct Starter {
    wanted: Option<Drive>,
    /// A countdown ran since it was wanted.
    counted: bool,
    /// When the start key was pressed last, until the status shows it.
    pressed: Option<Instant>,
    /// The cars stand because this connection pressed the key.
    halted_here: bool,
    start: Option<u8>,
    press_wait: Duration,
}

impl Default for Starter {
    fn default() -> Starter {
        Starter::new(PRESS_WAIT)
    }
}

impl Starter {
    /// One that waits `press_wait` for a press to show.
    pub fn new(press_wait: Duration) -> Starter {
        Starter {
            wanted: None,
            counted: false,
            pressed: None,
            halted_here: false,
            start: None,
            press_wait,
        }
    }

    /// The service wants `drive` of the cars.
    pub fn want(&mut self, drive: Drive) {
        if self.wanted == Some(drive) {
            return;
        }
        self.wanted = Some(drive);
        // A countdown under way counts (one begun at the track); lights
        // just gone out (7) do not, a new countdown is wanted.
        self.counted = self.start.is_some_and(|start| (2..=6).contains(&start));
    }

    /// What the service wants of the cars, once it said.
    pub fn wanted(&self) -> Option<Drive> {
        self.wanted
    }

    /// The status shows the start lights at `start` (at host time `at`):
    /// whether the start key was pressed at the track.
    pub fn seen(&mut self, start: u8, at: Instant) -> bool {
        if self
            .pressed
            .is_some_and(|pressed| at.saturating_duration_since(pressed) > self.press_wait)
        {
            tracing::debug!("Control Unit: the start key pressed did not show");
            self.pressed = None;
        }
        let before = self.start.replace(start);
        if (2..=7).contains(&start) {
            self.counted = true;
        }
        // A false start ends the countdown: one still wanted begins again.
        if start >= 8 {
            self.counted = false;
        }
        if start == 0 {
            self.halted_here = false;
        }
        let Some(before) = before else {
            return false;
        };
        let by_key = matches!(
            (before, start),
            (0, 1) | (1, 2) | (2..=7, 1) | (8..=9, 1..=2)
        );
        if !by_key {
            return false;
        }
        if self.pressed.take().is_some() {
            self.halted_here = start == 1;
            false
        } else {
            self.halted_here = false;
            true
        }
    }

    /// Whether to press the start key now (at host time `at`); if so, it
    /// counts as pressed.
    pub fn press(&mut self, at: Instant) -> bool {
        let (Some(wanted), Some(start)) = (self.wanted, self.start) else {
            return false;
        };
        if self.pressed.is_some() {
            return false;
        }
        let press = match wanted {
            // From 0 two presses, from 1 one; after a false start (8, 9)
            // one back to 1 (not known for sure).
            Drive::Countdown => !self.counted && matches!(start, 0 | 1 | 8 | 9),
            // A countdown under way is called off by a press (not known
            // for sure); it ends at 1.
            Drive::Halted => matches!(start, 0 | 2..=7),
            // Cars halted by this connection are released with a
            // countdown; those halted at the track stay, for the service
            // to follow the key.
            Drive::Free => start == 1 && self.halted_here,
        };
        if press {
            self.pressed = Some(at);
        }
        press
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamps_through(values: &[u8]) -> Vec<LightChange> {
        let mut lamps = Lamps::default();
        values.iter().flat_map(|&start| lamps.seen(start)).collect()
    }

    #[test]
    fn the_status_values_are_phases() {
        assert_eq!(Phase::of(0), Phase::Running);
        assert_eq!(Phase::of(1), Phase::Halted);
        assert_eq!(Phase::of(2), Phase::Counting(1));
        assert_eq!(Phase::of(6), Phase::Counting(5));
        assert_eq!(Phase::of(7), Phase::Out);
        assert_eq!(Phase::of(8), Phase::FalseStart);
        assert_eq!(Phase::of(9), Phase::FalseStart);
    }

    #[test]
    fn a_countdown_shows_its_reds_and_goes_out_once() {
        use LightChange::*;
        assert_eq!(
            lamps_through(&[0, 1, 2, 3, 4, 5, 6, 7, 0]),
            [Red(1), Red(2), Red(3), Red(4), Red(5), Out]
        );
        // A status missed between two polls: the reds still come, and 0
        // without 7 is out too.
        assert_eq!(
            lamps_through(&[1, 2, 4, 6, 0]),
            [Red(1), Red(2), Red(3), Red(4), Red(5), Out]
        );
    }

    #[test]
    fn a_false_start_is_reported_once() {
        use LightChange::*;
        assert_eq!(
            lamps_through(&[1, 2, 3, 8, 9, 9, 1, 2]),
            [Red(1), Red(2), FalseStart, Red(1)]
        );
        assert_eq!(lamps_through(&[3, 9]), [FalseStart]);
    }

    #[test]
    fn the_first_status_is_taken_as_it_is() {
        use LightChange::*;
        assert_eq!(lamps_through(&[4, 5, 7]), [Red(4), Out]);
        assert_eq!(lamps_through(&[9, 1]), []);
        assert_eq!(lamps_through(&[0, 1, 0]), []);
    }

    fn starter(drive: Drive, start: u8) -> (Starter, Instant) {
        let at = Instant::now();
        let mut starter = Starter::default();
        starter.seen(start, at);
        starter.want(drive);
        (starter, at)
    }

    #[test]
    fn a_countdown_takes_two_presses_from_running_cars() {
        let (mut starter, at) = starter(Drive::Countdown, 0);
        assert!(starter.press(at));
        // Not again until it shows.
        assert!(!starter.press(at));
        assert!(!starter.seen(1, at));
        assert!(starter.press(at));
        assert!(!starter.seen(2, at));
        for start in [3, 4, 5, 6, 7, 0] {
            assert!(!starter.press(at));
            assert!(!starter.seen(start, at));
        }
        // Done: the cars drive although a countdown is still wanted.
        assert!(!starter.press(at));
    }

    #[test]
    fn a_countdown_takes_one_press_from_halted_cars() {
        let (mut starter, at) = starter(Drive::Countdown, 1);
        assert!(starter.press(at));
        assert!(!starter.seen(2, at));
        assert!(!starter.press(at));
    }

    #[test]
    fn a_countdown_begun_at_the_track_needs_no_press() {
        let (mut starter, at) = starter(Drive::Free, 1);
        assert!(starter.seen(2, at), "the key at the track");
        starter.want(Drive::Countdown);
        assert!(!starter.press(at));
    }

    #[test]
    fn a_pause_presses_once_while_the_cars_drive() {
        let (mut starter, at) = starter(Drive::Halted, 0);
        assert!(starter.press(at));
        assert!(!starter.seen(1, at));
        assert!(!starter.press(at));
    }

    #[test]
    fn a_pause_calls_a_countdown_off() {
        let (mut starter, at) = starter(Drive::Halted, 4);
        assert!(starter.press(at));
        assert!(!starter.seen(1, at));
        assert!(!starter.press(at));
    }

    #[test]
    fn cars_halted_here_are_released_with_a_countdown() {
        let (mut starter, at) = starter(Drive::Halted, 0);
        assert!(starter.press(at));
        starter.seen(1, at);
        starter.want(Drive::Free);
        assert!(starter.press(at));
        assert!(!starter.seen(2, at));
        assert!(!starter.press(at));
    }

    #[test]
    fn cars_halted_at_the_track_stay_halted() {
        let (mut starter, at) = starter(Drive::Free, 0);
        assert!(!starter.press(at));
        assert!(starter.seen(1, at), "the key at the track");
        assert!(!starter.press(at));
    }

    #[test]
    fn a_press_that_does_not_show_is_made_again() {
        let (mut starter, at) = starter(Drive::Halted, 0);
        assert!(starter.press(at));
        let later = at + PRESS_WAIT + Duration::from_millis(1);
        starter.seen(0, later);
        assert!(starter.press(later));
    }

    #[test]
    fn nothing_is_pressed_before_the_service_or_the_status_said() {
        let at = Instant::now();
        let mut starter = Starter::default();
        starter.seen(0, at);
        assert!(!starter.press(at));
        let mut starter = Starter::default();
        starter.want(Drive::Halted);
        assert!(!starter.press(at));
    }

    #[test]
    fn a_countdown_wanted_as_the_lights_go_out_is_a_new_one() {
        // A pause pressed at 7, and a resume before the status showed it.
        let (mut starter, at) = starter(Drive::Free, 7);
        starter.want(Drive::Halted);
        assert!(starter.press(at));
        starter.want(Drive::Countdown);
        assert!(!starter.press(at), "not before the pause shows");
        assert!(!starter.seen(1, at));
        assert!(starter.press(at));
        assert!(!starter.seen(2, at));
    }

    #[test]
    fn a_false_start_in_a_countdown_still_wanted_begins_it_again() {
        let (mut starter, at) = starter(Drive::Countdown, 1);
        assert!(starter.press(at));
        starter.seen(2, at);
        starter.seen(3, at);
        assert!(!starter.press(at));
        assert!(!starter.seen(8, at));
        starter.seen(9, at);
        assert!(starter.press(at), "back to all reds");
        assert!(!starter.seen(1, at));
        assert!(starter.press(at), "and on to the countdown");
        assert!(!starter.seen(2, at));
        assert!(!starter.press(at));
    }

    #[test]
    fn after_a_false_start_a_new_countdown_begins() {
        let (mut starter, at) = starter(Drive::Halted, 9);
        assert!(!starter.press(at));
        starter.want(Drive::Countdown);
        assert!(starter.press(at));
        assert!(!starter.seen(1, at));
        assert!(starter.press(at));
        assert!(!starter.seen(2, at));
    }
}
