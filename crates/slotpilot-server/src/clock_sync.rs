//! Matching a device's clock to the host's, from clock samples.
//!
//! A clock sample is a question to the device and its answer: the host
//! time the question was sent, the device time in the answer and the host
//! time the answer came back. The device read its clock somewhere between
//! the two host times, so the sample pins the device clock to the host
//! clock to within half its round trip (its width).
//!
//! [`ClockSync`] keeps the narrowest sample of each second over the last
//! 32 seconds. The narrowest of them all is the anchor; the drift between
//! the two clocks is a weighted least-squares slope over the seconds whose
//! sample is not much wider than the anchor (at least 4 of them, spanning
//! at least 8 s; otherwise the drift counts as 0). A device time maps to
//! host time and back through the anchor and the drift.
//!
//! Its accuracy is half the anchor's round trip plus the largest distance
//! of a sample used from the fitted line, growing by 100 ppm of the time
//! since the newest sample when samples stop. The accuracy published is
//! the worst of the last 10 s, rounded up to whole milliseconds, so it
//! changes seldom.
//!
//! Two device clocks are related only through the host's: a time on
//! device B becomes one on the main device through B's fit and the main
//! device's ([`ClockSync::to_main`]), and the error is the sum of both.
//!
//! Host times are nanoseconds since any origin the caller keeps fixed;
//! device times are [`Timestamp`]s, already extended past any wrap of the
//! device's counter. Everything here is plain arithmetic, so it is tested
//! without devices.

// Nothing calls it yet: the device group takes it up next.
#![allow(dead_code)]

use std::time::Duration;

use slotpilot_core::Timestamp;

/// Samples with a longer round trip are ignored.
pub const MAX_ROUND_TRIP: Duration = Duration::from_millis(250);
/// The narrowest sample is kept per bucket of this length of host time.
const BUCKET_NS: u64 = 1_000_000_000;
/// How many buckets (seconds) the fit looks back.
const BUCKETS: u64 = 32;
/// Buckets needed before the clock counts as synced.
const SYNCED_BUCKETS: usize = 3;
/// Buckets and time span needed before a drift is fitted.
const DRIFT_BUCKETS: usize = 4;
const DRIFT_SPAN_NS: i128 = 8_000_000_000;
/// A sample takes part in the drift fit when at most twice as wide as the
/// anchor plus this.
const WIDTH_SLACK_NS: u64 = 1_000_000;
/// How fast the accuracy is assumed to degrade once samples stop.
const STALE_PPM: u64 = 100;
/// The published accuracy is the worst over this much host time.
const PUBLISH_WINDOW_NS: u64 = 10_000_000_000;

/// Whether a device's clock can be mapped yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncState {
    /// Too few samples so far.
    Syncing,
    /// Enough samples: times map between the device and the host.
    Synced,
}

/// What became of a sample given to [`ClockSync::add`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    /// Ignored: its answer came before its question, or its round trip
    /// was too long.
    Rejected,
    /// Taken into account.
    Kept,
    /// The device's clock went back, so everything known about it was
    /// dropped and this sample started afresh.
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sample {
    /// Host time the question was sent, ns.
    sent: u64,
    /// Device time in the answer, ns since the device clock's origin.
    device: i128,
    /// Host time the answer came back, ns.
    received: u64,
}

impl Sample {
    fn width(&self) -> u64 {
        self.received - self.sent
    }

    /// The host time halfway through the round trip, ns.
    fn mid(&self) -> i128 {
        i128::from(self.sent) + i128::from(self.width() / 2)
    }

    /// Device minus host time at the midpoint, ns.
    fn offset(&self) -> i128 {
        self.device - self.mid()
    }
}

/// The line through the samples: device time = `device` + (host − `mid`)
/// × (1 + `drift`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fit {
    mid: i128,
    device: i128,
    drift: f64,
    /// Accuracy when the newest sample came, ns.
    accuracy: u64,
    /// Host time of the newest sample, ns.
    newest: u64,
}

/// One device's clock matched to the host's. See the module docs.
#[derive(Debug, Clone, Default)]
pub struct ClockSync {
    /// The narrowest sample per bucket, by bucket number, oldest first.
    buckets: Vec<(u64, Sample)>,
    /// The sample given last, to notice the device clock going back.
    last: Option<Sample>,
    fit: Option<Fit>,
    /// Accuracy (ns) after each sample, by host time, for publishing.
    history: Vec<(u64, u64)>,
}

impl ClockSync {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets every sample, as for a new connection, which may bring a
    /// new clock.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Takes a sample: the question sent at host time `sent`, answered
    /// with device time `device`, the answer received at host time
    /// `received` (host times in ns).
    pub fn add(&mut self, sent: u64, device: Timestamp, received: u64) -> Added {
        if received < sent || received - sent > MAX_ROUND_TRIP.as_nanos() as u64 {
            return Added::Rejected;
        }
        let sample = Sample {
            sent,
            device: device.since_origin().as_nanos() as i128,
            received,
        };
        let went_back = self
            .last
            .is_some_and(|last| sample.device < last.device - i128::from(sample.width()));
        if went_back {
            self.reset();
        }
        self.last = Some(sample);
        self.keep(sample);
        self.refit(sample.received);
        if went_back { Added::Reset } else { Added::Kept }
    }

    /// Whether times map yet.
    pub fn state(&self) -> SyncState {
        if self.buckets.len() >= SYNCED_BUCKETS {
            SyncState::Synced
        } else {
            SyncState::Syncing
        }
    }

    /// Device time `at` as host time (ns), once synced. Times before the
    /// host's origin come out as the origin.
    pub fn to_host(&self, at: Timestamp) -> Option<u64> {
        let fit = self.synced_fit()?;
        let along = (at.since_origin().as_nanos() as i128 - fit.device) as f64;
        let host = fit.mid + (along / (1.0 + fit.drift)).round() as i128;
        Some(u64::try_from(host.max(0)).unwrap_or(u64::MAX))
    }

    /// Host time `host` (ns) as device time, once synced. Times before
    /// the device clock's origin come out as the origin.
    pub fn to_device(&self, host: u64) -> Option<Timestamp> {
        let fit = self.synced_fit()?;
        let along = i128::from(host) - fit.mid;
        let device = fit.device + along + (along as f64 * fit.drift).round() as i128;
        Some(timestamp(device))
    }

    /// Time `at` on this device's clock as a time on the clock of `main`,
    /// once both are synced.
    pub fn to_main(&self, main: &ClockSync, at: Timestamp) -> Option<Timestamp> {
        main.to_device(self.to_host(at)?)
    }

    /// How far a time mapped now (host time `now`, ns) may be off, at
    /// most; `None` before the first sample.
    pub fn accuracy(&self, now: u64) -> Option<Duration> {
        let fit = self.fit?;
        let stale = now.saturating_sub(fit.newest).saturating_mul(STALE_PPM) / 1_000_000;
        Some(Duration::from_nanos(fit.accuracy.saturating_add(stale)))
    }

    /// The accuracy to show: the worst over the last 10 s, in ns.
    fn published(&self, now: u64) -> Option<u64> {
        let current = self.accuracy(now)?.as_nanos() as u64;
        let since = now.saturating_sub(PUBLISH_WINDOW_NS);
        Some(
            self.history
                .iter()
                .filter(|(at, _)| *at >= since)
                .map(|(_, accuracy)| *accuracy)
                .fold(current, u64::max),
        )
    }

    /// The accuracy to show at host time `now`: the worst over the last
    /// 10 s, rounded up to whole ms; `None` before the first sample.
    pub fn accuracy_ms(&self, now: u64) -> Option<u64> {
        self.published(now).map(ceil_ms)
    }

    /// The accuracy to show for times mapped onto the clock of `main`
    /// ([`Self::to_main`]): both errors added, rounded up to whole ms.
    pub fn accuracy_on_main_ms(&self, main: &ClockSync, now: u64) -> Option<u64> {
        Some(ceil_ms(
            self.published(now)?.saturating_add(main.published(now)?),
        ))
    }

    fn synced_fit(&self) -> Option<Fit> {
        (self.state() == SyncState::Synced)
            .then_some(self.fit)
            .flatten()
    }

    /// Keeps `sample` if it is the narrowest of its bucket, and drops the
    /// buckets that fell out of the window.
    fn keep(&mut self, sample: Sample) {
        let bucket = sample.received / BUCKET_NS;
        match self.buckets.binary_search_by_key(&bucket, |(at, _)| *at) {
            Ok(i) => {
                if sample.width() < self.buckets[i].1.width() {
                    self.buckets[i].1 = sample;
                }
            }
            Err(i) => self.buckets.insert(i, (bucket, sample)),
        }
        let newest = self.buckets.last().map_or(bucket, |(at, _)| *at);
        self.buckets.retain(|(at, _)| at + BUCKETS > newest);
    }

    fn refit(&mut self, now: u64) {
        let Some(anchor) = self
            .buckets
            .iter()
            .map(|(_, sample)| *sample)
            .min_by_key(|sample| (sample.width(), std::cmp::Reverse(sample.received)))
        else {
            self.fit = None;
            return;
        };
        let limit = 2 * anchor.width() + WIDTH_SLACK_NS;
        let used: Vec<Sample> = self
            .buckets
            .iter()
            .map(|(_, sample)| *sample)
            .filter(|sample| sample.width() <= limit)
            .collect();
        // Host time and offset relative to the anchor, with a weight that
        // favours narrow samples.
        let points: Vec<(f64, f64, f64)> = used
            .iter()
            .map(|sample| {
                let width = (sample.width() + WIDTH_SLACK_NS) as f64;
                (
                    (sample.mid() - anchor.mid()) as f64,
                    (sample.offset() - anchor.offset()) as f64,
                    1.0 / (width * width),
                )
            })
            .collect();
        let span = used.iter().map(Sample::mid).max().unwrap_or_default()
            - used.iter().map(Sample::mid).min().unwrap_or_default();
        let drift = if points.len() >= DRIFT_BUCKETS && span >= DRIFT_SPAN_NS {
            slope(&points)
        } else {
            0.0
        };
        let residual = points
            .iter()
            .map(|(x, y, _)| (y - drift * x).abs())
            .fold(0.0, f64::max);
        let accuracy = anchor.width() / 2 + residual.ceil() as u64;
        let newest = self.last.map_or(now, |last| last.received.max(now));
        self.fit = Some(Fit {
            mid: anchor.mid(),
            device: anchor.device,
            drift,
            accuracy,
            newest,
        });
        self.history
            .retain(|(at, _)| *at + PUBLISH_WINDOW_NS >= now);
        self.history.push((now, accuracy));
    }
}

/// The weighted least-squares slope of `(x, y, weight)` points.
fn slope(points: &[(f64, f64, f64)]) -> f64 {
    let total: f64 = points.iter().map(|(_, _, w)| w).sum();
    let mean_x = points.iter().map(|(x, _, w)| w * x).sum::<f64>() / total;
    let mean_y = points.iter().map(|(_, y, w)| w * y).sum::<f64>() / total;
    let (num, den) = points.iter().fold((0.0, 0.0), |(num, den), (x, y, w)| {
        let dx = x - mean_x;
        (num + w * dx * (y - mean_y), den + w * dx * dx)
    });
    if den > 0.0 { num / den } else { 0.0 }
}

fn timestamp(ns: i128) -> Timestamp {
    Timestamp::from_duration(Duration::from_nanos(
        u64::try_from(ns.max(0)).unwrap_or(u64::MAX),
    ))
}

fn ceil_ms(ns: u64) -> u64 {
    ns.div_ceil(1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;
    const S: u64 = 1_000_000_000;

    /// A device clock running at `1 + drift` times the host's, showing
    /// `offset` ns at host time 0 (offset may be negative).
    #[derive(Clone, Copy)]
    struct Device {
        offset: i128,
        drift: f64,
    }

    impl Device {
        fn at(&self, host: u64) -> i128 {
            self.offset + i128::from(host) + (host as f64 * self.drift).round() as i128
        }

        fn timestamp(&self, host: u64) -> Timestamp {
            timestamp(self.at(host))
        }

        /// A sample sent at `sent`, back after `width` ns, the device
        /// reading its clock `share` of the way through.
        fn sample(&self, sync: &mut ClockSync, sent: u64, width: u64, share: f64) -> Added {
            let read = sent + (width as f64 * share) as u64;
            sync.add(sent, self.timestamp(read), sent + width)
        }

        /// Samples every 250 ms from `from` to `to`, each `width` wide
        /// and read in the middle.
        fn feed(&self, sync: &mut ClockSync, from: u64, to: u64, width: u64) {
            let mut sent = from;
            while sent < to {
                self.sample(sync, sent, width, 0.5);
                sent += 250 * MS;
            }
        }
    }

    fn ns(at: Timestamp) -> i128 {
        at.since_origin().as_nanos() as i128
    }

    /// Deterministic pseudo-random numbers in `0..1`.
    struct Noise(u64);

    impl Noise {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    #[test]
    fn rejects_answers_before_questions_and_long_round_trips() {
        let mut sync = ClockSync::new();
        let device = Timestamp::from_millis(1_000);
        assert_eq!(sync.add(10 * MS, device, 9 * MS), Added::Rejected);
        assert_eq!(sync.add(0, device, 251 * MS), Added::Rejected);
        assert_eq!(sync.accuracy(S), None);
        assert_eq!(sync.add(0, device, 250 * MS), Added::Kept);
        assert!(sync.accuracy(S).is_some());
    }

    #[test]
    fn syncs_after_three_seconds_of_samples() {
        let device = Device {
            offset: 5 * i128::from(S),
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        device.feed(&mut sync, 0, 2 * S, 2 * MS);
        assert_eq!(sync.state(), SyncState::Syncing);
        assert_eq!(sync.to_host(Timestamp::from_millis(6_000)), None);
        assert_eq!(sync.to_device(S), None);
        device.feed(&mut sync, 2 * S, 2 * S + 1, 2 * MS);
        assert_eq!(sync.state(), SyncState::Synced);
    }

    #[test]
    fn maps_a_constant_offset_both_ways() {
        let device = Device {
            offset: 5 * i128::from(S),
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        device.feed(&mut sync, 0, 5 * S, 2 * MS);
        assert_eq!(sync.to_host(Timestamp::from_millis(9_000)), Some(4 * S));
        assert_eq!(sync.to_device(4 * S), Some(Timestamp::from_millis(9_000)));
        // At the newest sample: half its round trip, nothing stale yet.
        let newest = 4_750 * MS + 2 * MS;
        assert_eq!(sync.accuracy(newest), Some(Duration::from_millis(1)));
        assert_eq!(sync.accuracy_ms(newest), Some(1));
    }

    #[test]
    fn a_device_clock_behind_the_host_maps_too() {
        let device = Device {
            offset: -3 * i128::from(S),
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        device.feed(&mut sync, 10 * S, 15 * S, 2 * MS);
        assert_eq!(sync.to_host(Timestamp::from_millis(9_000)), Some(12 * S));
        assert_eq!(sync.to_device(12 * S), Some(Timestamp::from_millis(9_000)));
        // Before the device clock's origin.
        assert_eq!(sync.to_device(S), Some(Timestamp::from_millis(0)));
    }

    #[test]
    fn fits_a_drift_of_100_ppm() {
        let device = Device {
            offset: 7 * i128::from(S),
            drift: 100e-6,
        };
        let mut sync = ClockSync::new();
        device.feed(&mut sync, 0, 30 * S, 2 * MS);
        let drift = sync.fit.unwrap().drift;
        assert!((drift - 100e-6).abs() < 1e-6, "drift {drift}");
        // Without the drift, 10 s ahead would be off by 1 ms.
        let host = 40 * S;
        let mapped = ns(sync.to_device(host).unwrap());
        assert!((mapped - device.at(host)).abs() < 50_000);
        let back = sync.to_host(device.timestamp(host)).unwrap();
        assert!(back.abs_diff(host) < 50_000);
        assert!(sync.accuracy(30 * S).unwrap() <= Duration::from_micros(1_100));
    }

    #[test]
    fn no_drift_from_fewer_than_four_buckets_or_less_than_eight_seconds() {
        let device = Device {
            offset: 0,
            drift: 100e-6,
        };
        let mut sync = ClockSync::new();
        device.feed(&mut sync, 0, 3 * S, 2 * MS);
        assert_eq!(sync.fit.unwrap().drift, 0.0);
        device.feed(&mut sync, 3 * S, 7 * S, 2 * MS);
        assert_eq!(sync.buckets.len(), 7);
        assert_eq!(sync.fit.unwrap().drift, 0.0);
        device.feed(&mut sync, 7 * S, 10 * S, 2 * MS);
        assert_ne!(sync.fit.unwrap().drift, 0.0);

        // Few buckets, long apart.
        let mut sparse = ClockSync::new();
        for second in [0, 5, 10] {
            device.sample(&mut sparse, second * S, 2 * MS, 0.5);
        }
        assert_eq!(sparse.fit.unwrap().drift, 0.0);
    }

    #[test]
    fn keeps_the_narrowest_sample_of_each_second() {
        let device = Device {
            offset: 0,
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        // Read at the very end of a wide round trip: its midpoint is 20 ms off.
        device.sample(&mut sync, 0, 40 * MS, 1.0);
        assert_eq!(sync.accuracy(40 * MS), Some(Duration::from_millis(20)));
        device.sample(&mut sync, 100 * MS, 2 * MS, 0.5);
        assert_eq!(sync.buckets.len(), 1);
        assert_eq!(sync.buckets[0].1.width(), 2 * MS);
        // A wider one later in the same second does not replace it.
        device.sample(&mut sync, 500 * MS, 30 * MS, 0.0);
        assert_eq!(sync.buckets[0].1.width(), 2 * MS);
    }

    #[test]
    fn looks_back_32_seconds() {
        let device = Device {
            offset: 0,
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        device.sample(&mut sync, 0, MS, 0.5);
        device.feed(&mut sync, S, 32 * S, 10 * MS);
        assert_eq!(sync.buckets.len(), 32);
        assert_eq!(sync.fit.unwrap().mid, i128::from(MS / 2));
        device.feed(&mut sync, 32 * S, 33 * S, 10 * MS);
        assert_eq!(sync.buckets.len(), 32);
        assert_eq!(sync.buckets[0].1.width(), 10 * MS);
        assert_ne!(sync.fit.unwrap().mid, i128::from(MS / 2));
    }

    #[test]
    fn noisy_samples_with_outliers_map_within_the_accuracy() {
        let device = Device {
            offset: 123_456_789_012,
            drift: -40e-6,
        };
        let mut sync = ClockSync::new();
        let mut noise = Noise(7);
        let mut sent = 0;
        while sent < 40 * S {
            let width = if noise.next() < 0.1 {
                // Outliers: long, or not at all possible.
                (150.0 + 200.0 * noise.next()) as u64 * MS
            } else {
                (1.0 + 20.0 * noise.next() * noise.next()) as u64 * MS
            };
            device.sample(&mut sync, sent, width, noise.next());
            sent += 100 * MS;
        }
        assert_eq!(sync.state(), SyncState::Synced);
        let accuracy = sync.accuracy(sent).unwrap().as_nanos() as i128;
        assert!(accuracy <= 3 * i128::from(MS), "accuracy {accuracy}");
        for host in [10 * S, 25 * S, 39 * S, sent] {
            let error = ns(sync.to_device(host).unwrap()) - device.at(host);
            assert!(error.abs() <= accuracy, "{error} > {accuracy} at {host}");
            let back = sync.to_host(device.timestamp(host)).unwrap();
            assert!(i128::from(back.abs_diff(host)) <= accuracy);
        }
    }

    #[test]
    fn accuracy_degrades_by_100_ppm_once_samples_stop() {
        let device = Device {
            offset: 0,
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        device.feed(&mut sync, 0, 5 * S, 2 * MS);
        let newest = 4_750 * MS + 2 * MS;
        assert_eq!(sync.accuracy(newest), Some(Duration::from_millis(1)));
        assert_eq!(
            sync.accuracy(newest + 100 * S),
            Some(Duration::from_millis(11))
        );
        assert_eq!(sync.accuracy_ms(newest + 100 * S), Some(11));
        // Samples again: back to what they show.
        device.feed(&mut sync, 200 * S, 201 * S, 2 * MS);
        assert_eq!(sync.accuracy(200_752 * MS), Some(Duration::from_millis(1)));
    }

    #[test]
    fn publishes_the_worst_of_the_last_ten_seconds_rounded_up() {
        let device = Device {
            offset: 0,
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        device.sample(&mut sync, 0, 9 * MS, 0.5);
        assert_eq!(sync.accuracy(9 * MS), Some(Duration::from_micros(4_500)));
        assert_eq!(sync.accuracy_ms(9 * MS), Some(5));
        device.feed(&mut sync, S, 5 * S, 2 * MS);
        let newest = 4_752 * MS;
        assert_eq!(sync.accuracy(newest), Some(Duration::from_millis(1)));
        assert_eq!(sync.accuracy_ms(newest), Some(5));
        device.feed(&mut sync, 5 * S, 11 * S, 2 * MS);
        assert_eq!(sync.accuracy_ms(10_752 * MS), Some(1));
    }

    #[test]
    fn a_device_clock_going_back_starts_afresh() {
        let device = Device {
            offset: 60 * i128::from(S),
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        device.feed(&mut sync, 0, 5 * S, 2 * MS);
        // Back by less than the width: a late reading, kept.
        let last = device.at(4_750 * MS + MS);
        let back = timestamp(last - i128::from(MS));
        assert_eq!(sync.add(5 * S, back, 5 * S + 2 * MS), Added::Kept);
        assert_eq!(sync.state(), SyncState::Synced);
        // A restarted device: its clock starts again from 0.
        let restarted = Device {
            offset: -6 * i128::from(S),
            drift: 0.0,
        };
        assert_eq!(
            restarted.sample(&mut sync, 6 * S, 2 * MS, 0.5),
            Added::Reset
        );
        assert_eq!(sync.state(), SyncState::Syncing);
        assert_eq!(sync.buckets.len(), 1);
        restarted.feed(&mut sync, 6 * S + 250 * MS, 9 * S, 2 * MS);
        assert_eq!(sync.to_host(Timestamp::from_millis(2_000)), Some(8 * S));
    }

    #[test]
    fn reset_forgets_everything() {
        let device = Device {
            offset: 0,
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        device.feed(&mut sync, 0, 5 * S, 2 * MS);
        sync.reset();
        assert_eq!(sync.state(), SyncState::Syncing);
        assert_eq!(sync.accuracy(5 * S), None);
        assert_eq!(sync.accuracy_ms(5 * S), None);
    }

    #[test]
    fn maps_another_device_onto_the_main_device() {
        let main = Device {
            offset: 1_000 * i128::from(S),
            drift: 30e-6,
        };
        let other = Device {
            offset: 20 * i128::from(S),
            drift: -70e-6,
        };
        let mut main_sync = ClockSync::new();
        let mut other_sync = ClockSync::new();
        let mut sent = S;
        while sent < 30 * S {
            // Both answers come back at the same moment.
            main.sample(&mut main_sync, sent, 1_600_000, 0.5);
            other.sample(&mut other_sync, sent - 1_400_000, 3 * MS, 0.5);
            sent += 250 * MS;
        }
        // The newest answers: ±0.8 ms and ±1.5 ms.
        let host = 29_750 * MS + 1_600_000;
        let mapped = other_sync
            .to_main(&main_sync, other.timestamp(host))
            .unwrap();
        assert!((ns(mapped) - main.at(host)).abs() < 50_000);
        assert_eq!(other_sync.accuracy_ms(host), Some(2));
        assert_eq!(main_sync.accuracy_ms(host), Some(1));
        assert_eq!(other_sync.accuracy_on_main_ms(&main_sync, host), Some(3));

        // Nothing until both are synced.
        let fresh = ClockSync::new();
        assert_eq!(other_sync.to_main(&fresh, other.timestamp(host)), None);
        assert_eq!(fresh.to_main(&main_sync, other.timestamp(host)), None);
        assert_eq!(other_sync.accuracy_on_main_ms(&fresh, host), None);
    }

    #[test]
    fn device_times_past_a_32_bit_millisecond_counter_map() {
        let device = Device {
            offset: i128::from(u32::MAX) * i128::from(MS) + 5 * i128::from(S),
            drift: 0.0,
        };
        let mut sync = ClockSync::new();
        device.feed(&mut sync, 0, 5 * S, 2 * MS);
        let at = Timestamp::from_millis(u64::from(u32::MAX) + 9_000);
        assert_eq!(sync.to_host(at), Some(4 * S));
        assert_eq!(sync.to_device(4 * S), Some(at));
    }
}
