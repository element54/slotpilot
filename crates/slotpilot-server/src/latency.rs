//! How long a pass takes to show in the browsers, as an upper bound: how
//! old the pass was when it arrived from the controller, plus the time the
//! service took to send the snapshot, plus the round trip to a browser
//! until it drew it.
//!
//! After a snapshot with a pass the service sends a `probe`; each browser
//! answers with `probe_ack` once it has drawn the snapshot, naming its
//! display. The answers are measured and kept per display.
//!
//! Measuring is off until an administrator switches it on, and off again
//! after a restart: no probe is sent and no browser answers meanwhile.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use serde::Serialize;
use slotpilot_core::time::saturating_millis;

/// What a pass may take until it shows.
pub const LIMIT: Duration = Duration::from_millis(200);
/// Probes kept for answers; older ones are forgotten.
pub const MAX_PROBES: usize = 64;
/// An answer later than this no longer counts.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// Displays kept; answers from more are measured but not kept.
pub const MAX_DISPLAYS: usize = 32;
/// Characters of a display's name kept: room for a long view id and
/// most of its lanes, so that displays of many lanes keep apart.
pub const MAX_DISPLAY_NAME: usize = 128;
/// Measurements kept per display for the median.
const KEPT_PER_DISPLAY: usize = 500;

/// One pass shown on one display; all times in ms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Measurement {
    pub display: String,
    /// Counting from 0.
    pub lane: usize,
    /// How old the pass was when it arrived: up to one poll of the
    /// controller.
    pub controller_ms: u64,
    /// From its arrival until the snapshot was sent.
    pub service_ms: u64,
    /// From sending the snapshot until the browser said it drew it.
    pub round_trip_ms: u64,
    /// The sum: at most this long until it showed.
    pub total_ms: u64,
}

/// A display's measurements summed up; times in ms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DisplayLatency {
    pub display: String,
    pub count: usize,
    /// Of the latest measurements kept.
    pub median_ms: u64,
    pub max_ms: u64,
    /// How many took longer than [`LIMIT`].
    pub over_limit: usize,
    pub last: Measurement,
}

struct Probe {
    id: u64,
    lane: usize,
    sent: Instant,
    controller_ms: u64,
    service_ms: u64,
}

#[derive(Default)]
struct Display {
    count: usize,
    max_ms: u64,
    over_limit: usize,
    recent: VecDeque<u64>,
    last: Option<Measurement>,
}

/// The probes sent and the measurements per display.
#[derive(Default)]
pub struct Latency {
    on: bool,
    next_id: u64,
    probes: VecDeque<Probe>,
    displays: BTreeMap<String, Display>,
}

impl Latency {
    /// Whether passes are measured.
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Switches measuring on or off; switched off, answers to the probes
    /// sent so far no longer count. The measurements stay.
    pub fn set_on(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.probes.clear();
        }
    }

    /// Notes a snapshot with a pass of `lane`, which was `age` old when it
    /// arrived at `received`, sent to the browsers at `sent`; returns the
    /// probe's id.
    pub fn probe(&mut self, lane: usize, age: Duration, received: Instant, sent: Instant) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        if self.probes.len() >= MAX_PROBES {
            self.probes.pop_front();
        }
        self.probes.push_back(Probe {
            id,
            lane,
            sent,
            controller_ms: saturating_millis(age),
            service_ms: saturating_millis(sent.saturating_duration_since(received)),
        });
        id
    }

    /// A browser showing `display` drew the snapshot of probe `id` at
    /// `now`; `None` if the probe is unknown or too old.
    pub fn ack(&mut self, id: u64, display: &str, now: Instant) -> Option<Measurement> {
        let probe = self.probes.iter().find(|probe| probe.id == id)?;
        let round_trip = now.saturating_duration_since(probe.sent);
        if round_trip > PROBE_TIMEOUT {
            return None;
        }
        let display: String = display.trim().chars().take(MAX_DISPLAY_NAME).collect();
        let round_trip_ms = saturating_millis(round_trip);
        let measurement = Measurement {
            display: display.clone(),
            lane: probe.lane,
            controller_ms: probe.controller_ms,
            service_ms: probe.service_ms,
            round_trip_ms,
            total_ms: probe.controller_ms + probe.service_ms + round_trip_ms,
        };
        if self.displays.len() < MAX_DISPLAYS || self.displays.contains_key(&display) {
            let kept = self.displays.entry(display).or_default();
            kept.count += 1;
            kept.max_ms = kept.max_ms.max(measurement.total_ms);
            if measurement.total_ms > saturating_millis(LIMIT) {
                kept.over_limit += 1;
            }
            if kept.recent.len() >= KEPT_PER_DISPLAY {
                kept.recent.pop_front();
            }
            kept.recent.push_back(measurement.total_ms);
            kept.last = Some(measurement.clone());
        }
        Some(measurement)
    }

    /// Every display measured, by name.
    pub fn report(&self) -> Vec<DisplayLatency> {
        self.displays
            .iter()
            .filter_map(|(name, kept)| {
                let mut recent: Vec<u64> = kept.recent.iter().copied().collect();
                recent.sort_unstable();
                Some(DisplayLatency {
                    display: name.clone(),
                    count: kept.count,
                    median_ms: recent.get(recent.len() / 2).copied().unwrap_or_default(),
                    max_ms: kept.max_ms,
                    over_limit: kept.over_limit,
                    last: kept.last.clone()?,
                })
            })
            .collect()
    }

    /// Forgets the measurements, e.g. to start afresh before a race.
    pub fn clear(&mut self) {
        self.displays.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn a_measurement_adds_up_the_age_the_service_and_the_round_trip() {
        let start = Instant::now();
        let mut latency = Latency::default();
        let id = latency.probe(0, ms(40), start, start + ms(2));
        let measured = latency.ack(id, "tv", start + ms(32)).unwrap();
        assert_eq!(
            measured,
            Measurement {
                display: "tv".into(),
                lane: 0,
                controller_ms: 40,
                service_ms: 2,
                round_trip_ms: 30,
                total_ms: 72,
            }
        );
        // Every browser answers the same probe.
        assert_eq!(
            latency.ack(id, "tower", start + ms(52)).unwrap().total_ms,
            92
        );
        assert_eq!(latency.ack(id + 1, "tv", start + ms(60)), None);
    }

    #[test]
    fn switching_off_forgets_the_probes_but_keeps_the_measurements() {
        let start = Instant::now();
        let mut latency = Latency::default();
        assert!(!latency.is_on());
        latency.set_on(true);
        let first = latency.probe(0, ms(10), start, start);
        latency.ack(first, "tv", start + ms(20)).unwrap();
        let second = latency.probe(0, ms(10), start, start);
        latency.set_on(false);
        assert!(!latency.is_on());
        assert_eq!(latency.ack(second, "tv", start + ms(20)), None);
        assert_eq!(latency.report()[0].count, 1);
    }

    #[test]
    fn displays_are_summed_up_with_median_maximum_and_how_many_were_too_slow() {
        let start = Instant::now();
        let mut latency = Latency::default();
        for (round_trip, display) in [(10, "tv"), (30, "tv"), (250, "tv"), (20, "phone")] {
            let id = latency.probe(1, ms(0), start, start);
            latency.ack(id, display, start + ms(round_trip)).unwrap();
        }
        let report = latency.report();
        assert_eq!(report.len(), 2);
        let tv = report.iter().find(|d| d.display == "tv").unwrap();
        assert_eq!(tv.count, 3);
        assert_eq!(tv.median_ms, 30);
        assert_eq!(tv.max_ms, 250);
        assert_eq!(tv.over_limit, 1);
        assert_eq!(tv.last.total_ms, 250);
        let phone = report.iter().find(|d| d.display == "phone").unwrap();
        assert_eq!((phone.count, phone.over_limit), (1, 0));

        latency.clear();
        assert!(latency.report().is_empty());
    }

    #[test]
    fn old_probes_are_forgotten() {
        let start = Instant::now();
        let mut latency = Latency::default();
        let first = latency.probe(0, ms(0), start, start);
        for _ in 0..MAX_PROBES {
            latency.probe(0, ms(0), start, start);
        }
        assert_eq!(latency.ack(first, "tv", start), None);

        let late = latency.probe(0, ms(0), start, start);
        assert_eq!(latency.ack(late, "tv", start + PROBE_TIMEOUT + ms(1)), None);
    }

    #[test]
    fn display_names_are_kept_short_and_their_number_limited() {
        let start = Instant::now();
        let mut latency = Latency::default();
        let id = latency.probe(0, ms(0), start, start);
        let whole = "ü".repeat(128);
        assert_eq!(latency.ack(id, &whole, start).unwrap().display, whole);
        let long = "x".repeat(200);
        let measured = latency.ack(id, &long, start).unwrap();
        assert_eq!(measured.display.chars().count(), 128);
        assert_eq!(MAX_DISPLAY_NAME, 128);
        for n in 0..MAX_DISPLAYS + 5 {
            latency.ack(id, &format!("display {n}"), start);
        }
        assert_eq!(latency.report().len(), MAX_DISPLAYS);
    }

    #[test]
    fn long_display_names_that_differ_late_stay_two_displays() {
        let start = Instant::now();
        let mut latency = Latency::default();
        let id = latency.probe(0, ms(0), start, start);
        let name = |lanes: &str| format!("{}.lanes {lanes}", "p".repeat(81));
        latency.ack(id, &name("1,2,3,4,5,6,7,8,9,10,11,12,13,14"), start);
        latency.ack(id, &name("1,2,3,4,5,6,7,8,9,10,11,12,13,15"), start);
        let report = latency.report();
        assert_eq!(report.len(), 2);
        assert!(report.iter().all(|d| d.count == 1));
    }
}
