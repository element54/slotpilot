//! Debounces the inputs, as an OSRP device does: a change begins at its
//! first edge and has that edge's time; an edge that comes less than the
//! debounce time after the one before belongs to the same change; the
//! change counts once the input held its new level for that long. An input
//! back at its old level by then did not change.
//!
//! The kernel can debounce too, but for chips without a debouncer of their
//! own (the Raspberry Pi's) it does so with a timer that counts in whole
//! scheduler ticks, and stamps the change when the timer ran out.

use std::collections::BTreeMap;
use std::time::Duration;

/// How much longer a level only seen by reading the inputs again (after
/// lost edges) must hold: its edge may still be on its way, and knows the
/// time.
const DOUBT: Duration = Duration::from_millis(10);

/// An input that changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Change {
    pub pin: u8,
    pub high: bool,
    /// The time of the first edge, on the clock of the edges.
    pub at: Duration,
    /// The edges got lost: `at` is only when the new level was seen.
    pub unsure: bool,
}

#[derive(Debug, Clone, Copy)]
struct Settling {
    first: Duration,
    last: Duration,
    unsure: bool,
}

#[derive(Debug, Clone)]
struct Input {
    debounce: Duration,
    /// The debounced level.
    reported: bool,
    /// The level after the latest edge.
    raw: bool,
    settling: Option<Settling>,
}

impl Input {
    /// When the change under way counts, unless another edge comes.
    fn due(&self) -> Option<Duration> {
        self.settling.map(|settling| {
            let doubt = if settling.unsure {
                DOUBT
            } else {
                Duration::ZERO
            };
            settling.last + self.debounce + doubt
        })
    }

    /// Ends the change under way if it is due by `until`, and gives it if
    /// the level is a new one.
    fn settle(&mut self, pin: u8, until: Duration) -> Option<Change> {
        if self.due()? > until {
            return None;
        }
        let settling = self.settling.take()?;
        if self.raw == self.reported {
            return None;
        }
        self.reported = self.raw;
        Some(Change {
            pin,
            high: self.raw,
            at: settling.first,
            unsure: settling.unsure,
        })
    }
}

/// The inputs by pin.
#[derive(Debug, Clone, Default)]
pub(crate) struct Debouncer {
    inputs: BTreeMap<u8, Input>,
}

impl Debouncer {
    /// Adds an input that is at `high` now.
    pub(crate) fn add(&mut self, pin: u8, high: bool, debounce: Duration) {
        self.inputs.insert(
            pin,
            Input {
                debounce,
                reported: high,
                raw: high,
                settling: None,
            },
        );
    }

    /// Takes in an edge of `pin` to the level `high`; gives the change
    /// before it, if that had settled by then.
    pub(crate) fn edge(&mut self, pin: u8, high: bool, at: Duration) -> Option<Change> {
        let input = self.inputs.get_mut(&pin)?;
        let settled = input.settle(pin, at);
        input.raw = high;
        match &mut input.settling {
            Some(settling) if settling.unsure => {
                // The edge that was missing.
                *settling = Settling {
                    first: at,
                    last: settling.last.max(at),
                    unsure: false,
                };
            }
            Some(settling) => settling.last = settling.last.max(at),
            none => {
                *none = Some(Settling {
                    first: at,
                    last: at,
                    unsure: false,
                });
            }
        }
        settled
    }

    /// `pin` was read as `high` at `at`, after edges got lost. A level its
    /// edges do not tell of begins a change whose time is not known.
    pub(crate) fn read(&mut self, pin: u8, high: bool, at: Duration) {
        let Some(input) = self.inputs.get_mut(&pin) else {
            return;
        };
        if input.raw == high {
            return;
        }
        input.raw = high;
        match &mut input.settling {
            Some(settling) => settling.last = settling.last.max(at),
            none => {
                *none = Some(Settling {
                    first: at,
                    last: at,
                    unsure: true,
                });
            }
        }
    }

    /// The changes settled by `until`, if no more edges up to then are to
    /// come.
    pub(crate) fn settle(&mut self, until: Duration) -> Vec<Change> {
        self.inputs
            .iter_mut()
            .filter_map(|(&pin, input)| input.settle(pin, until))
            .collect()
    }

    /// When the next change counts, if one is under way.
    pub(crate) fn next_due(&self) -> Option<Duration> {
        self.inputs.values().filter_map(Input::due).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: Duration = Duration::from_micros(500);

    fn us(micros: u64) -> Duration {
        Duration::from_micros(micros)
    }

    fn idle() -> Debouncer {
        let mut inputs = Debouncer::default();
        inputs.add(4, true, HALF);
        inputs
    }

    fn sure(high: bool, at: u64) -> Change {
        Change {
            pin: 4,
            high,
            at: us(at),
            unsure: false,
        }
    }

    #[test]
    fn a_change_counts_after_the_debounce_time_and_has_the_first_edges_time() {
        let mut inputs = idle();
        assert_eq!(inputs.next_due(), None);
        assert_eq!(inputs.edge(4, false, us(1_000)), None);
        assert_eq!(inputs.next_due(), Some(us(1_500)));
        assert_eq!(inputs.settle(us(1_499)), []);
        assert_eq!(inputs.settle(us(1_500)), [sure(false, 1_000)]);
        assert_eq!(inputs.settle(us(9_000)), []);
        assert_eq!(inputs.next_due(), None);
    }

    #[test]
    fn a_bouncing_contact_is_one_change() {
        let mut inputs = idle();
        for (at, high) in [(1_000, false), (1_200, true), (1_600, false)] {
            assert_eq!(inputs.edge(4, high, us(at)), None);
        }
        assert_eq!(inputs.settle(us(2_099)), []);
        assert_eq!(inputs.settle(us(2_100)), [sure(false, 1_000)]);
    }

    #[test]
    fn a_pulse_shorter_than_the_debounce_time_is_dropped() {
        let mut inputs = idle();
        inputs.edge(4, false, us(1_000));
        inputs.edge(4, true, us(1_100));
        assert_eq!(inputs.settle(us(5_000)), []);
        // The kernel may read the level only after such a pulse.
        inputs.edge(4, true, us(6_000));
        assert_eq!(inputs.settle(us(9_000)), []);
    }

    #[test]
    fn edges_read_late_still_give_every_change() {
        let mut inputs = idle();
        assert_eq!(inputs.edge(4, false, us(1_000)), None);
        assert_eq!(inputs.edge(4, true, us(6_000)), Some(sure(false, 1_000)));
        assert_eq!(inputs.settle(us(9_000)), [sure(true, 6_000)]);
    }

    #[test]
    fn a_level_without_its_edge_is_an_unsure_change() {
        let mut inputs = idle();
        inputs.read(4, true, us(1_000));
        assert_eq!(inputs.next_due(), None, "nothing new");
        inputs.read(4, false, us(2_000));
        assert_eq!(inputs.settle(us(12_499)), []);
        assert_eq!(
            inputs.settle(us(12_500)),
            [Change {
                unsure: true,
                ..sure(false, 2_000)
            }]
        );
    }

    #[test]
    fn an_edge_that_comes_after_all_gives_the_time() {
        let mut inputs = idle();
        inputs.read(4, false, us(2_000));
        assert_eq!(inputs.edge(4, false, us(1_990)), None);
        assert_eq!(inputs.settle(us(2_500)), [sure(false, 1_990)]);
    }

    #[test]
    fn pins_that_are_no_inputs_are_ignored() {
        let mut inputs = idle();
        assert_eq!(inputs.edge(5, false, us(1)), None);
        inputs.read(5, false, us(1));
        assert_eq!(inputs.settle(us(9_000)), []);
    }
}
