//! Planning heats for races with more drivers than lanes: who drives on
//! which lane in which heat.

use crate::qualifying::ParticipantId;

/// How drivers change lanes from one heat they drive to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneRotation {
    /// Each driver moves up one lane per heat they drive; from the last lane back to
    /// the first.
    Sequential,
    /// Drivers change lanes so that they are not next to the same drivers
    /// as in their heat before, as far as the lane count allows. With two or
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

/// The version of the plans made here. Raise it whenever the same drivers
/// and lanes are put into other heats than before: a run is rebuilt from
/// its journal by planning it again, which needs the same plan.
pub const HEAT_PLAN_VERSION: u32 = 1;

/// Heats in which every participant drives once on every lane in `lanes`.
///
/// `lanes` are the track lanes to use, in order; `participants` are in
/// seeding order, and the first heat puts them on `lanes` in that order.
/// With more participants than lanes there is one heat per participant,
/// every heat is full, and each participant sits out the heats they do not
/// drive. With fewer participants than lanes there is one heat per lane
/// and some lanes stay empty. A lane left empty has no seat.
///
/// From twice as many participants as lanes, nobody drives two heats in a
/// row; with fewer, as few as possible do. Where that leaves a choice (more
/// than twice as many participants as lanes), the same participants meet as
/// rarely as possible, and `rotation` makes no difference.
pub fn rotation_heats(
    participants: &[ParticipantId],
    lanes: &[usize],
    rotation: LaneRotation,
) -> Vec<Vec<Seat>> {
    if participants.is_empty() || lanes.is_empty() {
        return Vec::new();
    }
    if participants.len() == 2 * lanes.len() {
        // Whoever sits out a heat has to drive the next one, so the same
        // two halves take turns.
        let (first, second) = participants.split_at(lanes.len());
        return take_turns(vec![
            rotation_heats(first, lanes, rotation),
            rotation_heats(second, lanes, rotation),
        ]);
    }
    // Slots move round a circle of `slots` places, one per heat; the places
    // in `offsets` are on the track, one per lane.
    let slots = participants.len().max(lanes.len());
    let offsets: Vec<usize> = if participants.len() > 2 * lanes.len() {
        varied_offsets(lanes.len(), slots)
    } else {
        (0..lanes.len())
            .map(|position| lane_offset(position, slots, rotation))
            .collect()
    };
    let mut owner: Vec<Option<usize>> = vec![None; slots];
    let mut next = 0..participants.len();
    for &offset in &offsets {
        owner[offset] = next.next();
    }
    for slot in owner.iter_mut().filter(|slot| slot.is_none()) {
        *slot = next.next();
    }
    let turns = if participants.len() > lanes.len() {
        restful_turns(&offsets, slots)
    } else {
        (0..slots).collect()
    };
    turns
        .into_iter()
        .map(|turn| {
            lanes
                .iter()
                .zip(&offsets)
                .filter_map(|(&lane, &offset)| {
                    owner[(offset + slots - turn) % slots].map(|i| Seat {
                        lane,
                        participant: participants[i],
                    })
                })
                .collect()
        })
        .collect()
}

/// For each distance on the circle of `slots` places, how many pairs of
/// `offsets` are that far apart. This is both how many heats two
/// participants that far apart share, and how many participants drive both
/// of two heats that many turns apart.
fn distances(offsets: &[usize], slots: usize) -> Vec<usize> {
    let mut counts = vec![0; slots];
    for (i, &a) in offsets.iter().enumerate() {
        for &b in &offsets[..i] {
            counts[(a + slots - b) % slots] += 1;
            counts[(b + slots - a) % slots] += 1;
        }
    }
    counts
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Whether going round the circle by the distances nobody shares reaches
/// every turn, so that all heats can follow each other without anyone
/// driving twice in a row.
fn allows_breaks(counts: &[usize]) -> bool {
    let slots = counts.len();
    (1..slots)
        .filter(|&distance| counts[distance] == 0)
        .fold(slots, gcd)
        == 1
}

/// The order of the turns of the circle in which as few participants as
/// possible drive two heats in a row, beginning with turn 0.
fn restful_turns(offsets: &[usize], slots: usize) -> Vec<usize> {
    let counts = distances(offsets, slots);
    let mut turns = vec![0];
    let mut most = 0;
    while turns.len() < slots {
        // Steps between heats in which at most `most` participants drive
        // twice in a row. `turns` holds every multiple of `reached`; each
        // step that leads elsewhere repeats the walk so far from there.
        turns = vec![0];
        let mut reached = slots;
        for step in (1..slots).filter(|&step| counts[step] <= most) {
            let next = gcd(reached, step);
            let walk = turns.clone();
            for _ in 1..reached / next {
                let start = turns[turns.len() - 1] + step;
                turns.extend(walk.iter().map(|turn| (start + turn) % slots));
            }
            reached = next;
        }
        most += 1;
    }
    turns
}

/// Places for `lanes` lanes on a circle of `slots` places, more than twice
/// as many, so that the same participants meet as rarely as possible while
/// nobody has to drive twice in a row.
///
/// It looks for places where no two participants share more than one heat,
/// then two and so on, from the fewest that could be possible. Each search
/// stops after a fixed number of tries, as plans are also made for every
/// preview.
fn varied_offsets(lanes: usize, slots: usize) -> Vec<usize> {
    let fewest = (lanes * (lanes - 1)).div_ceil(slots - 1);
    (fewest..lanes)
        .find_map(|limit| {
            let mut search = OffsetSearch {
                lanes,
                slots,
                limit,
                best: None,
                tries: 3_000,
            };
            search.extend(&mut vec![0]);
            search.best.map(|(_, offsets)| offsets)
        })
        // Neighbouring places always leave enough breaks.
        .unwrap_or_else(|| (0..lanes).collect())
}

/// How unevenly the meetings are spread over the participants. Never falls
/// when a lane is added.
fn unevenness(counts: &[usize]) -> usize {
    counts.iter().map(|count| count * count).sum()
}

struct OffsetSearch {
    lanes: usize,
    slots: usize,
    /// The most heats two participants may share.
    limit: usize,
    /// The most even places found so far, with their unevenness.
    best: Option<(usize, Vec<usize>)>,
    tries: usize,
}

impl OffsetSearch {
    fn extend(&mut self, offsets: &mut Vec<usize>) {
        let counts = distances(offsets, self.slots);
        let cost = unevenness(&counts);
        if counts.iter().any(|&count| count > self.limit)
            || self.best.as_ref().is_some_and(|(best, _)| cost >= *best)
            || !allows_breaks(&counts)
        {
            return;
        }
        if offsets.len() == self.lanes {
            self.best = Some((cost, offsets.clone()));
            return;
        }
        for offset in offsets[offsets.len() - 1] + 1..self.slots {
            if self.tries == 0 {
                return;
            }
            self.tries -= 1;
            offsets.push(offset);
            self.extend(offsets);
            offsets.pop();
        }
    }
}

/// Puts the heats of several groups into one order in which the groups take
/// turns.
fn take_turns(groups: Vec<Vec<Vec<Seat>>>) -> Vec<Vec<Seat>> {
    let rounds = groups.iter().map(Vec::len).max().unwrap_or(0);
    let mut groups: Vec<_> = groups.into_iter().map(Vec::into_iter).collect();
    (0..rounds)
        .flat_map(|_| {
            groups
                .iter_mut()
                .filter_map(Iterator::next)
                .collect::<Vec<_>>()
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
/// The groups are as even in size as possible. Within a group, participants
/// take `lanes` in their given order. Without rotation each group drives one
/// heat; with rotation each group drives through the lanes as in
/// [`rotation_heats`], and the groups take turns heat by heat.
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
    let heats = groups
        .iter()
        .map(|group| match rotation {
            Some(rotation) => rotation_heats(group, lanes, rotation),
            None => vec![
                lanes
                    .iter()
                    .zip(group)
                    .map(|(&lane, &participant)| Seat { lane, participant })
                    .collect(),
            ],
        })
        .collect();
    take_turns(heats)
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
            full(&[&[0, 1, 2], &[3, 4, 0], &[1, 2, 3], &[4, 0, 1], &[2, 3, 4]])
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
            full(&[&[0, 1], &[2, 3], &[1, 0], &[3, 2]])
        );
    }

    /// How many participants drive in both of two heats in a row, at most.
    fn most_in_a_row(heats: &[Vec<Seat>]) -> usize {
        let in_both = |pair: &[Vec<Seat>]| {
            pair[0]
                .iter()
                .filter(|seat| pair[1].iter().any(|s| s.participant == seat.participant))
                .count()
        };
        heats.windows(2).map(in_both).max().unwrap_or(0)
    }

    /// How many heats any two participants share, at most.
    fn most_meetings(heats: &[Vec<Seat>], participants: u32) -> usize {
        let drives = |heat: &[Seat], p: u32| heat.iter().any(|seat| seat.participant.0 == p);
        (0..participants)
            .flat_map(|a| (0..a).map(move |b| (a, b)))
            .map(|(a, b)| {
                heats
                    .iter()
                    .filter(|heat| drives(heat, a) && drives(heat, b))
                    .count()
            })
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn six_drivers_on_two_lanes_rest_between_heats_and_meet_once() {
        let heats = rotation_heats(&ids(6), &[0, 1], LaneRotation::Sequential);
        assert_eq!(
            table(&heats, 2),
            full(&[&[0, 1], &[4, 5], &[2, 3], &[5, 0], &[3, 4], &[1, 2]])
        );
        assert_eq!(most_meetings(&heats, 6), 1);
    }

    #[test]
    fn two_halves_take_turns_with_twice_as_many_drivers_as_lanes() {
        let heats = rotation_heats(&ids(4), &[0, 1], LaneRotation::Sequential);
        assert_eq!(
            table(&heats, 2),
            full(&[&[0, 1], &[2, 3], &[1, 0], &[3, 2]])
        );
    }

    #[test]
    fn as_few_drivers_as_possible_drive_twice_in_a_row() {
        for rotation in [LaneRotation::Sequential, LaneRotation::Alternating] {
            for count in 1..=8usize {
                let lanes: Vec<usize> = (0..count).collect();
                for drivers in count + 1..=40 {
                    let heats = rotation_heats(&ids(drivers as u32), &lanes, rotation);
                    // Those who sat out fill the next heat first.
                    let unavoidable = (2 * count).saturating_sub(drivers);
                    assert_eq!(
                        most_in_a_row(&heats),
                        unavoidable,
                        "{drivers} on {count} lanes"
                    );
                    assert_eq!(heats[0].len(), count);
                    for (i, seat) in heats[0].iter().enumerate() {
                        assert_eq!((seat.lane, seat.participant.0), (i, i as u32));
                    }
                }
            }
        }
    }

    #[test]
    fn the_same_drivers_meet_rarely() {
        // Lanes, drivers from and to, and the most heats two of them share.
        for (count, from, to, most) in [
            (2, 5, 40, 1),
            (3, 7, 8, 2),
            (3, 9, 40, 1),
            (4, 9, 9, 3),
            (4, 10, 14, 2),
            (4, 15, 40, 1),
            (5, 14, 20, 2),
            (6, 15, 18, 3),
            (6, 19, 40, 2),
            (8, 24, 40, 3),
        ] {
            let lanes: Vec<usize> = (0..count).collect();
            for drivers in from..=to {
                let heats = rotation_heats(&ids(drivers), &lanes, LaneRotation::Sequential);
                let met = most_meetings(&heats, drivers);
                assert!(met <= most, "{drivers} on {count} lanes meet {met} times");
            }
        }
    }

    #[test]
    fn rotating_groups_rest_between_heats() {
        for drivers in 5..=20 {
            let heats = group_heats(
                &ids(drivers),
                &[0, 1, 2, 3],
                GroupSeeding::Spread,
                Some(LaneRotation::Alternating),
            );
            assert_each_lane_once(&heats, drivers, &[0, 1, 2, 3]);
            assert_eq!(most_in_a_row(&heats), 0, "{drivers} drivers");
        }
    }

    #[test]
    fn big_fields_and_many_lanes_are_planned_too() {
        let lanes: Vec<usize> = (0..16).collect();
        for drivers in [17, 31, 32, 33, 48, 100] {
            let heats = rotation_heats(&ids(drivers), &lanes, LaneRotation::Alternating);
            assert_each_lane_once(&heats, drivers, &lanes);
        }
    }
}
