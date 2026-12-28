//! A set of lanes, for what one input reports for several of them.

/// A set of lanes, counting from 0, in lane order: whom a chaos button or
/// switch belongs to. Usually one lane, none for one that belongs to no
/// lane, several where they share it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Lanes(u32);

/// The last lane told apart, one no track has: any past it counts as it,
/// so that an unknown lane stays unknown instead of becoming no lane.
const UNKNOWN: usize = u32::BITS as usize - 1;

const _: () = assert!(slotpilot_core::MAX_LANES <= UNKNOWN);

impl Lanes {
    /// No lane.
    pub const NONE: Lanes = Lanes(0);

    /// The lanes as they are written: the first in `lane`, as from before
    /// an input could have several, and all of them in `lanes` only where
    /// there are several.
    pub fn written(lane: Option<usize>, lanes: &[usize]) -> Lanes {
        lane.into_iter().chain(lanes.iter().copied()).collect()
    }

    /// Whether there is no lane.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// How many lanes there are.
    pub fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    /// The first lane; `None` without one.
    pub fn first(self) -> Option<usize> {
        self.iter().next()
    }

    /// The lanes in order.
    pub fn iter(self) -> impl Iterator<Item = usize> {
        (0..=UNKNOWN).filter(move |lane| self.0 >> lane & 1 == 1)
    }

    /// Every lane if there are several, else none: what is written beside
    /// the first.
    pub fn several(self) -> Vec<usize> {
        if self.len() > 1 {
            self.iter().collect()
        } else {
            Vec::new()
        }
    }

    /// Those of the lanes that a track with `count` lanes has.
    pub fn of_track(self, count: usize) -> Lanes {
        self.iter().filter(|&lane| lane < count).collect()
    }
}

impl FromIterator<usize> for Lanes {
    fn from_iter<I: IntoIterator<Item = usize>>(lanes: I) -> Lanes {
        let bits = lanes.into_iter().map(|lane| 1 << lane.min(UNKNOWN));
        Lanes(bits.fold(0, |set, lane| set | lane))
    }
}

impl From<Option<usize>> for Lanes {
    fn from(lane: Option<usize>) -> Lanes {
        lane.into_iter().collect()
    }
}

impl From<usize> for Lanes {
    fn from(lane: usize) -> Lanes {
        Some(lane).into()
    }
}

impl<const N: usize> From<[usize; N]> for Lanes {
    fn from(lanes: [usize; N]) -> Lanes {
        lanes.into_iter().collect()
    }
}

impl std::fmt::Debug for Lanes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lanes_are_kept_once_and_in_order() {
        let lanes = Lanes::from([4, 0, 4, 2]);
        assert_eq!(lanes.iter().collect::<Vec<_>>(), [0, 2, 4]);
        assert_eq!((lanes.len(), lanes.first()), (3, Some(0)));
        assert_eq!(format!("{lanes:?}"), "{0, 2, 4}");
        assert_eq!(lanes.of_track(3), Lanes::from([0, 2]));
        assert!(lanes.of_track(0).is_empty());
    }

    #[test]
    fn a_lane_no_track_has_is_not_no_lane() {
        assert!(Lanes::from(None).is_empty());
        assert_eq!(Lanes::NONE.first(), None);
        assert!(!Lanes::from(99).is_empty());
        assert!(
            Lanes::from(99)
                .of_track(slotpilot_core::MAX_LANES)
                .is_empty()
        );
        assert_eq!(Lanes::from([1, 99]).of_track(2), Lanes::from(1));
    }

    #[test]
    fn only_several_lanes_are_written_beside_the_first() {
        for (lanes, first, several) in [
            (Lanes::NONE, None, vec![]),
            (Lanes::from(1), Some(1), vec![]),
            (Lanes::from([2, 1]), Some(1), vec![1, 2]),
        ] {
            assert_eq!((lanes.first(), lanes.several()), (first, several.clone()));
            assert_eq!(Lanes::written(first, &several), lanes);
        }
    }
}
