//! Watches a lane's start/finish sensor for bouncing: passes rejected as
//! too soon after the last counted one (the lane's minimum lap time) that
//! come in numbers hint at a sensor that reports one pass as several. The
//! passes themselves are already thrown away; the watch only tells race
//! control, once per bout, so it can raise the minimum lap time or look at
//! the sensor.

/// When a lane's sensor counts as bouncing, from the track profile: more
/// than `rejections` passes rejected as too soon within `laps` laps of the
/// lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BounceRule {
    /// How many passes rejected as too soon within `laps` laps are still
    /// fine; one more makes the notice.
    pub rejections: u32,
    /// How many laps of the lane the rejections are counted over; as many
    /// laps without one end a bout, so that the next may be noticed again.
    pub laps: u32,
}

impl Default for BounceRule {
    fn default() -> Self {
        Self {
            rejections: 2,
            laps: 5,
        }
    }
}

/// The watch over one lane's sensor for one driver in one run (or heat,
/// or qualifying run).
#[derive(Debug, Clone)]
pub struct BounceWatch {
    rule: BounceRule,
    /// The laps the lane had completed at each rejection still counted,
    /// oldest first.
    rejected_at: Vec<usize>,
    /// Whether the bout under way was noticed already.
    noticed: bool,
}

impl BounceWatch {
    pub fn new(rule: BounceRule) -> Self {
        Self {
            rule,
            rejected_at: Vec::new(),
            noticed: false,
        }
    }

    /// Whether `laps` lies outside the window of a rejection after `at`
    /// laps: `rule.laps` laps or more were completed since.
    fn outside(&self, at: usize, laps: usize) -> bool {
        laps.saturating_sub(at) >= self.rule.laps as usize
    }

    /// A pass of the lane was rejected as too soon after it had completed
    /// `laps` laps. Returns whether this makes the notice: the first time
    /// the rejections within the window exceed the rule in a bout.
    pub fn too_soon(&mut self, laps: usize) -> bool {
        let rejected_at = std::mem::take(&mut self.rejected_at);
        self.rejected_at = rejected_at
            .into_iter()
            .filter(|&at| !self.outside(at, laps))
            .collect();
        if self.rejected_at.is_empty() {
            // The laps since the last rejection were calm: a new bout.
            self.noticed = false;
        }
        self.rejected_at.push(laps);
        if !self.noticed && self.rejected_at.len() > self.rule.rejections as usize {
            self.noticed = true;
            return true;
        }
        false
    }

    /// Whether the lane, having completed `laps` laps, is in a bout that
    /// was noticed: until `rule.laps` laps passed without a rejection.
    pub fn bouncing(&self, laps: usize) -> bool {
        self.noticed
            && self
                .rejected_at
                .last()
                .is_some_and(|&at| !self.outside(at, laps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watch() -> BounceWatch {
        BounceWatch::new(BounceRule::default())
    }

    #[test]
    fn the_default_is_more_than_two_in_five_laps() {
        assert_eq!(
            BounceRule::default(),
            BounceRule {
                rejections: 2,
                laps: 5
            }
        );
    }

    #[test]
    fn up_to_the_rule_s_rejections_make_no_notice() {
        let mut watch = watch();
        assert!(!watch.too_soon(3));
        assert!(!watch.too_soon(3));
        assert!(!watch.bouncing(3));
    }

    #[test]
    fn one_rejection_more_makes_the_notice() {
        let mut watch = watch();
        watch.too_soon(3);
        watch.too_soon(3);
        assert!(watch.too_soon(3));
        assert!(watch.bouncing(3));
    }

    #[test]
    fn rejections_within_five_laps_count_together() {
        let mut watch = watch();
        watch.too_soon(10);
        watch.too_soon(12);
        assert!(watch.too_soon(14));
    }

    #[test]
    fn a_rejection_five_laps_back_no_longer_counts() {
        let mut watch = watch();
        watch.too_soon(10);
        watch.too_soon(12);
        assert!(!watch.too_soon(15));
        assert!(watch.too_soon(16));
    }

    #[test]
    fn a_bout_is_noticed_once() {
        let mut watch = watch();
        for _ in 0..3 {
            watch.too_soon(1);
        }
        assert!(!watch.too_soon(1));
        assert!(!watch.too_soon(3));
        assert!(!watch.too_soon(7));
        assert!(watch.bouncing(7));
    }

    #[test]
    fn five_calm_laps_end_the_bout() {
        let mut watch = watch();
        for _ in 0..3 {
            watch.too_soon(1);
        }
        assert!(watch.bouncing(5));
        assert!(!watch.bouncing(6));
        assert!(!watch.too_soon(6));
        assert!(!watch.too_soon(6));
        assert!(watch.too_soon(7));
    }

    #[test]
    fn rejections_four_laps_apart_keep_the_bout() {
        let mut watch = watch();
        for _ in 0..3 {
            watch.too_soon(1);
        }
        assert!(!watch.too_soon(5));
        assert!(!watch.too_soon(9));
        assert!(!watch.too_soon(9));
        assert!(!watch.too_soon(9));
        assert!(watch.bouncing(13));
    }

    #[test]
    fn the_rule_comes_from_the_track() {
        let mut watch = BounceWatch::new(BounceRule {
            rejections: 0,
            laps: 1,
        });
        assert!(watch.too_soon(0));
        assert!(!watch.bouncing(1));
        assert!(watch.too_soon(1));
    }
}
