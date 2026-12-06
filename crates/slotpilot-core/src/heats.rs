//! Planning heats for races with more drivers than lanes: who drives on
//! which lane in which heat.

use crate::qualifying::ParticipantId;

/// How drivers change lanes from one heat to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneRotation {
    /// Each driver moves up one lane per heat; from the last lane back to
    /// the first.
    Sequential,
    /// Drivers change lanes so that they are not next to the same drivers
    /// as in the heat before, as far as the lane count allows. With two or
    /// three lanes this is the same as sequential.
    Alternating,
}

/// How drivers are split into groups for heats that do not rotate through
/// all drivers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupSeeding {
    /// Neighbours in the given order drive together: the first group has
    /// the top of the order, the last group the bottom.
    Consecutive,
    /// The order is dealt out over the groups like cards, so that every
    /// group gets a similar mix.
    Spread,
}

/// One driver on one lane of a heat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seat {
    /// Track lane, counting from 0.
    pub lane: usize,
    pub participant: ParticipantId,
}

/// Heats in which every participant drives once on every lane in `lanes`.
///
/// `lanes` are the track lanes to use, in order; `participants` are in
/// seeding order, and the first heat puts them on `lanes` in that order.
/// With more participants than lanes there is one heat per participant,
/// every heat is full, and each participant sits out the heats they do not
/// drive. With fewer participants than lanes there is one heat per lane
/// and some lanes stay empty. A lane left empty has no seat.
pub fn rotation_heats(
    participants: &[ParticipantId],
    lanes: &[usize],
    rotation: LaneRotation,
) -> Vec<Vec<Seat>> {
    if participants.is_empty() || lanes.is_empty() {
        return Vec::new();
    }
    // Slots move round a circle of `slots` places, one per heat; the first
    // `lanes.len()` places are on the track (in the order of `offsets`).
    let slots = participants.len().max(lanes.len());
    let offsets: Vec<usize> = (0..lanes.len())
        .map(|position| lane_offset(position, slots, rotation))
        .collect();
    let mut owner: Vec<Option<usize>> = vec![None; slots];
    let mut next = 0..participants.len();
    for &offset in &offsets {
        owner[offset] = next.next();
    }
    for slot in owner.iter_mut().filter(|slot| slot.is_none()) {
        *slot = next.next();
    }
    (0..slots)
        .map(|heat| {
            lanes
                .iter()
                .zip(&offsets)
                .filter_map(|(&lane, &offset)| {
                    owner[(offset + slots - heat) % slots].map(|i| Seat {
                        lane,
                        participant: participants[i],
                    })
                })
                .collect()
        })
        .collect()
}

/// Where on the circle of `slots` places the lane at `position` sits.
/// Sequential lanes are neighbours on the circle; alternating lanes take
/// the places 0, 1, -1, 2, -2, … so that the distance between neighbouring
/// lanes differs from lane to lane.
fn lane_offset(position: usize, slots: usize, rotation: LaneRotation) -> usize {
    match rotation {
        LaneRotation::Sequential => position,
        LaneRotation::Alternating if position % 2 == 1 => position.div_ceil(2),
        LaneRotation::Alternating => (slots - position / 2) % slots,
    }
}

/// Heats in groups of at most `lanes.len()` participants.
///
/// The groups are as even in size as possible and drive one after the
/// other. Within a group, participants take `lanes` in their given order.
/// Without rotation each group drives one heat; with rotation each group
/// drives through the lanes as in [`rotation_heats`].
pub fn group_heats(
    participants: &[ParticipantId],
    lanes: &[usize],
    seeding: GroupSeeding,
    rotation: Option<LaneRotation>,
) -> Vec<Vec<Seat>> {
    if participants.is_empty() || lanes.is_empty() {
        return Vec::new();
    }
    let count = participants.len().div_ceil(lanes.len());
    let mut groups: Vec<Vec<ParticipantId>> = vec![Vec::new(); count];
    match seeding {
        GroupSeeding::Consecutive => {
            let (base, extra) = (participants.len() / count, participants.len() % count);
            let mut rest = participants;
            for (index, group) in groups.iter_mut().enumerate() {
                let (head, tail) = rest.split_at(base + usize::from(index < extra));
                group.extend_from_slice(head);
                rest = tail;
            }
        }
        GroupSeeding::Spread => {
            for (i, &participant) in participants.iter().enumerate() {
                groups[i % count].push(participant);
            }
        }
    }
    groups
        .iter()
        .flat_map(|group| match rotation {
            Some(rotation) => rotation_heats(group, lanes, rotation),
            None => vec![
                lanes
                    .iter()
                    .zip(group)
                    .map(|(&lane, &participant)| Seat { lane, participant })
                    .collect(),
            ],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(count: u32) -> Vec<ParticipantId> {
        (0..count).map(ParticipantId).collect()
    }

    /// Each heat as one entry per lane in `0..lanes`: the participant's
    /// number, or `None` for an empty lane.
    fn table(heats: &[Vec<Seat>], lanes: usize) -> Vec<Vec<Option<u32>>> {
        heats
            .iter()
            .map(|heat| {
                (0..lanes)
                    .map(|lane| {
                        heat.iter()
                            .find(|seat| seat.lane == lane)
                            .map(|seat| seat.participant.0)
                    })
                    .collect()
            })
            .collect()
    }

    fn full(rows: &[&[u32]]) -> Vec<Vec<Option<u32>>> {
        rows.iter()
            .map(|row| row.iter().copied().map(Some).collect())
            .collect()
    }

    /// Every participant drives exactly once on each lane, and nobody twice
    /// in a heat.
    fn assert_each_lane_once(heats: &[Vec<Seat>], participants: u32, lanes: &[usize]) {
        for p in 0..participants {
            for &lane in lanes {
                let times = heats
                    .iter()
                    .flatten()
                    .filter(|seat| seat.participant.0 == p && seat.lane == lane)
                    .count();
                assert_eq!(times, 1, "participant {p} on lane {lane}");
            }
        }
        for heat in heats {
            for (i, seat) in heat.iter().enumerate() {
                assert!(heat[..i].iter().all(|s| s.participant != seat.participant));
                assert!(heat[..i].iter().all(|s| s.lane != seat.lane));
            }
        }
    }

    #[test]
    fn sequential_rotation_moves_everyone_up_one_lane() {
        let heats = rotation_heats(&ids(4), &[0, 1, 2, 3], LaneRotation::Sequential);
        assert_eq!(
            table(&heats, 4),
            full(&[&[0, 1, 2, 3], &[3, 0, 1, 2], &[2, 3, 0, 1], &[1, 2, 3, 0]])
        );
    }

    #[test]
    fn alternating_rotation_changes_neighbours_on_four_lanes() {
        let heats = rotation_heats(&ids(4), &[0, 1, 2, 3], LaneRotation::Alternating);
        assert_eq!(
            table(&heats, 4),
            full(&[&[0, 1, 2, 3], &[2, 0, 3, 1], &[3, 2, 1, 0], &[1, 3, 0, 2]])
        );
    }

    #[test]
    fn alternating_is_sequential_on_two_and_three_lanes() {
        for lanes in [vec![0, 1], vec![0, 1, 2]] {
            let n = lanes.len() as u32;
            assert_eq!(
                rotation_heats(&ids(n), &lanes, LaneRotation::Alternating),
                rotation_heats(&ids(n), &lanes, LaneRotation::Sequential)
            );
        }
    }

    #[test]
    fn more_drivers_than_lanes_gives_one_full_heat_per_driver() {
        let heats = rotation_heats(&ids(5), &[0, 1, 2], LaneRotation::Sequential);
        assert_eq!(
            table(&heats, 3),
            full(&[&[0, 1, 2], &[4, 0, 1], &[3, 4, 0], &[2, 3, 4], &[1, 2, 3],])
        );
    }

    #[test]
    fn every_driver_drives_every_lane_once_for_all_sizes() {
        for rotation in [LaneRotation::Sequential, LaneRotation::Alternating] {
            for lanes in 1..=8usize {
                let lanes: Vec<usize> = (0..lanes).collect();
                for drivers in 1..=20u32 {
                    let heats = rotation_heats(&ids(drivers), &lanes, rotation);
                    assert_eq!(heats.len(), lanes.len().max(drivers as usize));
                    assert_each_lane_once(&heats, drivers, &lanes);
                    if drivers as usize >= lanes.len() {
                        assert!(heats.iter().all(|heat| heat.len() == lanes.len()));
                    }
                }
            }
        }
    }

    #[test]
    fn fewer_drivers_than_lanes_leaves_lanes_empty() {
        let heats = rotation_heats(&ids(2), &[0, 1, 2], LaneRotation::Sequential);
        assert_eq!(
            table(&heats, 3),
            vec![
                vec![Some(0), Some(1), None],
                vec![None, Some(0), Some(1)],
                vec![Some(1), None, Some(0)],
            ]
        );
    }

    #[test]
    fn rotation_uses_only_the_given_lanes() {
        let heats = rotation_heats(&ids(2), &[3, 1], LaneRotation::Sequential);
        assert_eq!(
            heats,
            vec![
                vec![
                    Seat {
                        lane: 3,
                        participant: ParticipantId(0)
                    },
                    Seat {
                        lane: 1,
                        participant: ParticipantId(1)
                    },
                ],
                vec![
                    Seat {
                        lane: 3,
                        participant: ParticipantId(1)
                    },
                    Seat {
                        lane: 1,
                        participant: ParticipantId(0)
                    },
                ],
            ]
        );
    }

    #[test]
    fn nothing_to_plan_without_drivers_or_lanes() {
        assert!(rotation_heats(&[], &[0, 1], LaneRotation::Sequential).is_empty());
        assert!(rotation_heats(&ids(3), &[], LaneRotation::Sequential).is_empty());
        assert!(group_heats(&[], &[0], GroupSeeding::Consecutive, None).is_empty());
        assert!(group_heats(&ids(3), &[], GroupSeeding::Spread, None).is_empty());
    }

    #[test]
    fn consecutive_groups_are_even_in_size() {
        let heats = group_heats(&ids(9), &[0, 1, 2, 3], GroupSeeding::Consecutive, None);
        assert_eq!(
            table(&heats, 4),
            vec![
                vec![Some(0), Some(1), Some(2), None],
                vec![Some(3), Some(4), Some(5), None],
                vec![Some(6), Some(7), Some(8), None],
            ]
        );
    }

    #[test]
    fn larger_consecutive_groups_come_first() {
        let heats = group_heats(&ids(5), &[0, 1, 2], GroupSeeding::Consecutive, None);
        assert_eq!(
            table(&heats, 3),
            vec![
                vec![Some(0), Some(1), Some(2)],
                vec![Some(3), Some(4), None],
            ]
        );
    }

    #[test]
    fn spread_groups_deal_out_the_order() {
        let heats = group_heats(&ids(6), &[0, 1, 2], GroupSeeding::Spread, None);
        assert_eq!(table(&heats, 3), full(&[&[0, 2, 4], &[1, 3, 5]]));
    }

    #[test]
    fn rotated_groups_drive_every_lane() {
        let heats = group_heats(
            &ids(4),
            &[0, 1],
            GroupSeeding::Consecutive,
            Some(LaneRotation::Sequential),
        );
        assert_eq!(
            table(&heats, 2),
            full(&[&[0, 1], &[1, 0], &[2, 3], &[3, 2]])
        );
    }
}
