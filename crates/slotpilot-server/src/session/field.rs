//! The field: the one list of who drives, for every kind of run. An entry
//! is a driver, or a team with its drivers, with their car; its place, if
//! it has one, is a lane of the track.
//!
//! A race in heats seats the whole field heat by heat; everything else is
//! driven by those who have a lane, and the others wait. Nobody is in the
//! field twice, and a lane has one entry at most.
//!
//! While a practice is driven the drivers change as race control says and
//! nobody else ([`Field::while_driven`]): who comes in waits, a lane left
//! free stays so, and who makes way for another waits.

use slotpilot_store::MAX_LANES;

use crate::protocol::{CarRef, DriverRef, EntrantDto, FieldEntryDto, LaneEntry};
use crate::roster::spontaneous_team;

use super::SessionError;

/// Who drives, in race control's order, and on which lanes.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Field {
    /// Each with the lane it has; one beyond the track's lanes counts as
    /// none, and has it again once a track with more lanes is chosen.
    entries: Vec<FieldEntryDto>,
    /// The car on each lane nobody is on, e.g. for a race without drivers.
    lane_cars: Vec<Option<CarRef>>,
    /// How many lanes the chosen track has.
    lanes: usize,
    /// The lanes are driven on: see [`Field::while_driven`].
    driven: bool,
}

/// Every driver of an entrant, the one who starts first.
fn crew(entrant: &EntrantDto) -> impl Iterator<Item = i64> + '_ {
    let starter = entrant.driver.id;
    std::iter::once(starter).chain(
        entrant
            .drivers
            .iter()
            .map(|driver| driver.id)
            .filter(move |&id| id != starter),
    )
}

/// Whether `a` and `b` have a driver in common.
fn overlap(a: &EntrantDto, b: &EntrantDto) -> bool {
    crew(a).any(|id| crew(b).any(|other| other == id))
}

/// Refused if a driver is listed twice among `entrants`.
fn nobody_twice<'a>(
    entrants: impl IntoIterator<Item = &'a EntrantDto>,
) -> Result<(), SessionError> {
    let mut seen = std::collections::HashSet::new();
    for entrant in entrants {
        // A crew lists its starter once more, but nobody else twice.
        let listed = entrant.drivers.iter().map(|driver| driver.id);
        let mut own = std::collections::HashSet::new();
        if !listed.into_iter().all(|id| own.insert(id)) {
            return Err(SessionError::DriverTwice);
        }
        if !crew(entrant).all(|id| seen.insert(id)) {
            return Err(SessionError::DriverTwice);
        }
    }
    Ok(())
}

/// `entrant` without the drivers of `gone`; `None` if nobody is left.
fn without(entrant: &EntrantDto, gone: &EntrantDto) -> Option<EntrantDto> {
    let leaves = |driver: &DriverRef| crew(gone).any(|id| id == driver.id);
    let left: Vec<DriverRef> = if entrant.drivers.is_empty() {
        vec![entrant.driver.clone()]
    } else {
        entrant.drivers.clone()
    }
    .into_iter()
    .filter(|driver| !leaves(driver))
    .collect();
    let first = left.first()?.clone();
    let team = match &entrant.team {
        Some(team) if team.id.is_some() => Some(team.clone()),
        _ if left.len() > 1 => Some(spontaneous_team(&left)),
        _ => None,
    };
    Some(EntrantDto {
        driver: first,
        car: entrant.car.clone(),
        drivers: if team.is_some() { left } else { Vec::new() },
        team,
    })
}

impl Field {
    /// An empty field on a track with `lanes` lanes.
    pub fn new(lanes: usize) -> Self {
        Self {
            lanes,
            ..Self::default()
        }
    }

    /// The field whose entries are `entrants`, each on its lane of
    /// `places` (in the same order), with `lane_cars` on the lanes nobody
    /// is on. A lane given twice stays with the first, and nobody comes in
    /// twice.
    pub fn restored(
        entrants: Vec<EntrantDto>,
        places: &[Option<usize>],
        lane_cars: Vec<Option<CarRef>>,
        lanes: usize,
    ) -> Self {
        let mut field = Self {
            lane_cars,
            ..Self::new(lanes)
        };
        for (index, entrant) in entrants.into_iter().enumerate() {
            let lane = places
                .get(index)
                .copied()
                .flatten()
                .filter(|&lane| lane < MAX_LANES && field.on(lane).is_none());
            if !field.entries.iter().any(|e| overlap(&e.entrant, &entrant)) {
                field.entries.push(FieldEntryDto { entrant, lane });
            }
        }
        field
    }

    /// The field that drives on the track's lanes as `entries` say, in lane
    /// order, as versions up to 0.3.0 kept it. A driver on two lanes stays
    /// on the first; lanes the track does not have were in no run.
    pub fn of_lanes(entries: Vec<LaneEntry>, lanes: usize) -> Self {
        let mut field = Self::new(lanes);
        for (lane, entry) in entries.into_iter().enumerate().take(lanes) {
            let known = |id: i64| {
                field
                    .entries
                    .iter()
                    .any(|e| crew(&e.entrant).any(|d| d == id))
            };
            match entry.driver {
                Some(driver) if !known(driver.id) && !entry.drivers.iter().any(|d| known(d.id)) => {
                    let entrant = EntrantDto {
                        driver,
                        car: entry.car,
                        team: entry.team,
                        drivers: entry.drivers,
                    };
                    field.entries.push(FieldEntryDto {
                        entrant,
                        lane: Some(lane),
                    });
                }
                _ => field.set_lane_car(lane, entry.car),
            }
        }
        field
    }

    /// Makes `change` while the lanes are driven on: nobody gets a lane or
    /// leaves the field but whom it names.
    pub fn while_driven<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> T {
        self.driven = true;
        let outcome = change(self);
        self.driven = false;
        outcome
    }

    /// Everyone in the field, in race control's order, with the lane of the
    /// chosen track they have.
    pub fn entries(&self) -> Vec<FieldEntryDto> {
        self.entries
            .iter()
            .map(|entry| FieldEntryDto {
                lane: self.placed(entry),
                ..entry.clone()
            })
            .collect()
    }

    /// The lane each entry has, also one the chosen track does not have.
    pub fn places(&self) -> Vec<Option<usize>> {
        self.entries.iter().map(|entry| entry.lane).collect()
    }

    /// The car on each lane nobody is on, by lane.
    pub fn lane_cars(&self) -> &[Option<CarRef>] {
        &self.lane_cars
    }

    pub fn entrants(&self) -> impl Iterator<Item = &EntrantDto> {
        self.entries.iter().map(|entry| &entry.entrant)
    }

    /// Those without a lane of the chosen track.
    pub fn waiting(&self) -> impl Iterator<Item = &EntrantDto> {
        self.entries
            .iter()
            .filter(|entry| self.placed(entry).is_none())
            .map(|entry| &entry.entrant)
    }

    /// Who drives what on each lane of the chosen track.
    pub fn lane_entries(&self) -> Vec<LaneEntry> {
        (0..self.lanes)
            .map(|lane| match self.on(lane) {
                Some(index) => self.entries[index].entrant.clone().into(),
                None => LaneEntry {
                    car: self.lane_cars.get(lane).cloned().flatten(),
                    ..LaneEntry::default()
                },
            })
            .collect()
    }

    fn placed(&self, entry: &FieldEntryDto) -> Option<usize> {
        entry.lane.filter(|&lane| lane < self.lanes)
    }

    /// Which entry has `lane`.
    fn on(&self, lane: usize) -> Option<usize> {
        self.entries.iter().position(|e| e.lane == Some(lane))
    }

    /// Which entry goes by driver `id`: the one who starts.
    fn find(&self, id: i64) -> Result<usize, SessionError> {
        self.entries
            .iter()
            .position(|entry| entry.entrant.driver.id == id)
            .ok_or(SessionError::UnknownDriver)
    }

    fn check_lane(&self, lane: usize) -> Result<(), SessionError> {
        if lane < self.lanes {
            Ok(())
        } else {
            Err(SessionError::UnknownLane)
        }
    }

    fn set_lane_car(&mut self, lane: usize, car: Option<CarRef>) {
        if self.lane_cars.len() <= lane {
            self.lane_cars.resize(lane + 1, None);
        }
        self.lane_cars[lane] = car;
    }

    fn free_lanes(&self) -> Vec<usize> {
        (0..self.lanes)
            .filter(|&lane| self.on(lane).is_none())
            .collect()
    }

    /// Makes `change` to who is in the field or to the lanes there are,
    /// and gives those without a lane the lanes that became free by it, in
    /// order. A lane left free while others waited stays free: race
    /// control wanted it so, and so does every lane while they are driven
    /// on.
    fn rearrange(&mut self, change: impl FnOnce(&mut Self)) {
        if self.driven {
            return change(self);
        }
        let waited = self.waiting().next().is_some();
        let kept_free = if waited {
            self.free_lanes()
        } else {
            Vec::new()
        };
        change(self);
        let mut open = self.free_lanes();
        open.retain(|lane| !kept_free.contains(lane));
        let mut given = Vec::new();
        for index in 0..self.entries.len() {
            if self.placed(&self.entries[index]).is_none() {
                let Some(lane) = open.get(given.len()) else {
                    break;
                };
                given.push((index, *lane));
            }
        }
        for (index, lane) in given {
            self.entries[index].lane = Some(lane);
            self.set_lane_car(lane, None);
        }
    }

    /// The chosen track has `lanes` lanes.
    pub fn set_lanes(&mut self, lanes: usize) {
        self.rearrange(|field| field.lanes = lanes);
    }

    /// `entrants` are the field, in this order: who was in it keeps the
    /// lane, the others get the lanes that are free.
    pub fn set(&mut self, entrants: Vec<EntrantDto>) -> Result<(), SessionError> {
        nobody_twice(&entrants)?;
        self.rearrange(|field| {
            let mut before = std::mem::take(&mut field.entries);
            field.entries = entrants
                .into_iter()
                .map(|entrant| {
                    let lane = before
                        .iter_mut()
                        .find(|entry| overlap(&entry.entrant, &entrant))
                        .and_then(|entry| entry.lane.take());
                    FieldEntryDto { entrant, lane }
                })
                .collect();
        });
        Ok(())
    }

    /// Adds `entrants` at the end, on the lanes that are free unless others
    /// wait already. A single driver who is in the field stays as they are;
    /// a team with one is refused.
    pub fn add(&mut self, entrants: Vec<EntrantDto>) -> Result<(), SessionError> {
        let new: Vec<EntrantDto> = entrants
            .into_iter()
            .filter(|entrant| {
                entrant.team.is_some() || !self.entrants().any(|known| overlap(known, entrant))
            })
            .collect();
        nobody_twice(self.entrants().chain(&new))?;
        self.rearrange(|field| {
            field
                .entries
                .extend(new.into_iter().map(|entrant| FieldEntryDto {
                    entrant,
                    lane: None,
                }));
        });
        Ok(())
    }

    /// Takes the entry of driver `id` out of the field; the first who waits
    /// gets the lane.
    pub fn remove(&mut self, id: i64) -> Result<(), SessionError> {
        let index = self.find(id)?;
        self.rearrange(|field| {
            field.entries.remove(index);
        });
        Ok(())
    }

    /// Puts the entry of driver `id` at place `to` of the list (from 0; the
    /// last beyond its end). Lanes stay as they are.
    pub fn reorder(&mut self, id: i64, to: usize) -> Result<(), SessionError> {
        let entry = self.entries.remove(self.find(id)?);
        self.entries.insert(to.min(self.entries.len()), entry);
        Ok(())
    }

    /// Puts the entry of driver `id` on `lane`, changing places with who is
    /// there; without a lane they wait.
    pub fn place(&mut self, id: i64, lane: Option<usize>) -> Result<(), SessionError> {
        let index = self.find(id)?;
        if let Some(lane) = lane {
            self.check_lane(lane)?;
            let other = self.on(lane);
            let before = self.entries[index].lane;
            if let Some(other) = other {
                self.entries[other].lane = before;
            }
            self.set_lane_car(lane, None);
        }
        self.entries[index].lane = lane;
        Ok(())
    }

    /// Puts `entrant` on `lane`, as race control picks for a lane:
    ///
    /// - who is in the field already moves there and changes places with
    ///   who is there; a driver taken from a team leaves it;
    /// - who is not comes in for who is there, who leaves the field (or
    ///   waits while the lanes are driven on);
    /// - nobody (`None`) frees the lane, which keeps `car`: who was there
    ///   leaves the field, or waits if others wait too, as then the field
    ///   is more than those on the lanes.
    pub fn assign(
        &mut self,
        lane: usize,
        entrant: Option<EntrantDto>,
        car: Option<CarRef>,
    ) -> Result<(), SessionError> {
        self.check_lane(lane)?;
        let there = self.on(lane);
        let Some(entrant) = entrant else {
            if let Some(index) = there {
                if self.driven || self.waiting().next().is_some() {
                    self.entries[index].lane = None;
                } else {
                    self.entries.remove(index);
                }
            }
            self.set_lane_car(lane, car);
            return Ok(());
        };
        nobody_twice([&entrant])?;
        self.set_lane_car(lane, None);
        // The entry on the lane that only changes: its car, or its crew.
        if let Some(index) = there
            && overlap(&self.entries[index].entrant, &entrant)
        {
            self.take_from_others(&entrant, index);
            let index = self.on(lane).unwrap_or(index);
            self.entries[index].entrant = entrant;
            return Ok(());
        }
        // Who moves here: the entry that has nobody else.
        let moves = self
            .entries
            .iter()
            .position(|e| overlap(&e.entrant, &entrant) && without(&e.entrant, &entrant).is_none());
        if let Some(index) = moves {
            let before = self.entries[index].lane;
            if let Some(there) = there {
                self.entries[there].lane = before;
            }
            self.entries[index].lane = Some(lane);
            self.take_from_others(&entrant, index);
            if let Some(index) = self.on(lane) {
                self.entries[index].entrant = entrant;
            }
            return Ok(());
        }
        self.take_from_others(&entrant, usize::MAX);
        let entry = FieldEntryDto {
            entrant,
            lane: Some(lane),
        };
        match there {
            Some(index) if self.driven => {
                self.entries[index].lane = None;
                self.entries.push(entry);
            }
            Some(index) => self.entries[index] = entry,
            None => self.entries.push(entry),
        }
        Ok(())
    }

    /// The drivers of `entrant` leave every entry but the one at `except`;
    /// an entry nobody is left of leaves the field.
    fn take_from_others(&mut self, entrant: &EntrantDto, except: usize) {
        let mut index = 0;
        self.entries.retain_mut(|entry| {
            index += 1;
            if index - 1 == except || !overlap(&entry.entrant, entrant) {
                return true;
            }
            match without(&entry.entrant, entrant) {
                Some(left) => {
                    entry.entrant = left;
                    true
                }
                None => false,
            }
        });
    }

    /// Replaces the entries with fresh copies of themselves, e.g. after a
    /// driver was renamed or deleted: each keeps the lane of the entry one
    /// of its drivers was in, and nobody else moves.
    pub fn refresh(&mut self, entrants: Vec<EntrantDto>, lane_cars: Vec<Option<CarRef>>) {
        let before = std::mem::take(&mut self.entries);
        self.entries = entrants
            .into_iter()
            .map(|entrant| {
                let lane = before
                    .iter()
                    .find(|entry| overlap(&entry.entrant, &entrant))
                    .and_then(|entry| entry.lane);
                FieldEntryDto { entrant, lane }
            })
            .collect();
        self.lane_cars = lane_cars;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::TeamRef;

    fn driver(id: i64) -> DriverRef {
        DriverRef::named(id, &format!("Driver {id}"), "DRV")
    }

    fn single(id: i64) -> EntrantDto {
        EntrantDto {
            driver: driver(id),
            car: None,
            team: None,
            drivers: Vec::new(),
        }
    }

    /// Drivers put together, the first starting.
    fn together(ids: &[i64]) -> EntrantDto {
        let drivers: Vec<_> = ids.iter().copied().map(driver).collect();
        EntrantDto {
            driver: drivers[0].clone(),
            car: None,
            team: Some(spontaneous_team(&drivers)),
            drivers,
        }
    }

    fn car(id: i64) -> CarRef {
        CarRef {
            id,
            name: format!("Car {id}"),
            scale: None,
            photo: None,
        }
    }

    fn of(lanes: usize, ids: &[i64]) -> Field {
        let mut field = Field::new(lanes);
        field
            .set(ids.iter().copied().map(single).collect())
            .unwrap();
        field
    }

    /// The starters in order, each with the lane they have.
    fn listed(field: &Field) -> Vec<(i64, Option<usize>)> {
        field
            .entries()
            .iter()
            .map(|entry| (entry.entrant.driver.id, entry.lane))
            .collect()
    }

    /// Who starts on each lane.
    fn on_lanes(field: &Field) -> Vec<Option<i64>> {
        field
            .lane_entries()
            .iter()
            .map(|entry| entry.driver.as_ref().map(|driver| driver.id))
            .collect()
    }

    #[test]
    fn the_first_of_a_new_field_get_the_lanes_and_the_others_wait() {
        let field = of(2, &[5, 3, 9]);
        assert_eq!(listed(&field), [(5, Some(0)), (3, Some(1)), (9, None)]);
        let waiting: Vec<_> = field.waiting().map(|e| e.driver.id).collect();
        assert_eq!(waiting, [9]);
    }

    #[test]
    fn a_driver_put_on_a_lane_is_in_the_field() {
        let mut field = Field::new(3);
        field.assign(2, Some(single(1)), None).unwrap();
        field.assign(0, Some(single(2)), None).unwrap();
        assert_eq!(listed(&field), [(1, Some(2)), (2, Some(0))]);
    }

    #[test]
    fn another_driver_on_a_lane_comes_in_for_the_one_there() {
        let mut field = of(2, &[1, 2]);
        field.assign(0, Some(single(3)), None).unwrap();
        assert_eq!(listed(&field), [(3, Some(0)), (2, Some(1))]);
        // Also where others wait: they are no more than before.
        let mut field = of(2, &[1, 2, 4]);
        field.assign(0, Some(single(3)), None).unwrap();
        assert_eq!(listed(&field), [(3, Some(0)), (2, Some(1)), (4, None)]);
    }

    #[test]
    fn a_driver_of_the_field_changes_places_with_the_one_on_the_lane() {
        let mut field = of(2, &[1, 2, 3]);
        // From lane to lane.
        field.assign(0, Some(single(2)), None).unwrap();
        assert_eq!(listed(&field), [(1, Some(1)), (2, Some(0)), (3, None)]);
        // From waiting.
        field.assign(0, Some(single(3)), None).unwrap();
        assert_eq!(listed(&field), [(1, Some(1)), (2, None), (3, Some(0))]);
    }

    #[test]
    fn a_lane_freed_drops_its_driver_unless_others_wait() {
        let mut field = of(2, &[1, 2]);
        field.assign(1, None, Some(car(7))).unwrap();
        assert_eq!(listed(&field), [(1, Some(0))]);
        assert_eq!(field.lane_entries()[1].car, Some(car(7)));

        let mut field = of(2, &[1, 2, 3]);
        field.assign(1, None, None).unwrap();
        assert_eq!(listed(&field), [(1, Some(0)), (2, None), (3, None)]);
        // Nobody moves up onto a lane left free on purpose.
        field.add(vec![single(4)]).unwrap();
        assert_eq!(on_lanes(&field), [Some(1), None]);
        field.remove(3).unwrap();
        assert_eq!(on_lanes(&field), [Some(1), None]);
        // Only onto one that becomes free.
        field.remove(1).unwrap();
        assert_eq!(listed(&field), [(2, Some(0)), (4, None)]);
    }

    #[test]
    fn a_lane_changes_its_car_or_crew_without_changing_the_field() {
        let mut field = of(2, &[1, 2]);
        let with_car = EntrantDto {
            car: Some(car(7)),
            ..single(1)
        };
        field.assign(0, Some(with_car.clone()), None).unwrap();
        assert_eq!(field.entrants().next(), Some(&with_car));
        field.assign(0, Some(together(&[1, 8])), None).unwrap();
        assert_eq!(listed(&field), [(1, Some(0)), (2, Some(1))]);
        // The other starts.
        field.assign(0, Some(together(&[8, 1])), None).unwrap();
        assert_eq!(listed(&field), [(8, Some(0)), (2, Some(1))]);
        // A driver of the field joins: their own entry is gone.
        field.assign(0, Some(together(&[8, 1, 2])), None).unwrap();
        assert_eq!(listed(&field), [(8, Some(0))]);
    }

    #[test]
    fn a_driver_taken_from_a_team_leaves_it() {
        let mut field = Field::new(3);
        field.set(vec![together(&[1, 2]), single(3)]).unwrap();
        field.assign(2, Some(single(1)), None).unwrap();
        assert_eq!(listed(&field), [(2, Some(0)), (3, Some(1)), (1, Some(2))]);
        // Two put together who are one now are no team.
        assert_eq!(field.entrants().next(), Some(&single(2)));

        let saved = EntrantDto {
            team: Some(TeamRef {
                id: Some(4),
                ..spontaneous_team(&[driver(1)])
            }),
            ..together(&[1, 2])
        };
        let mut field = Field::new(3);
        field.set(vec![saved.clone()]).unwrap();
        field.assign(1, Some(single(1)), None).unwrap();
        let left = field.entrants().next().unwrap();
        assert_eq!((left.driver.id, left.drivers.len()), (2, 1));
        assert_eq!(left.team, saved.team);
    }

    #[test]
    fn nobody_is_in_the_field_twice() {
        let mut field = of(2, &[1]);
        let twice = Err(SessionError::DriverTwice);
        assert_eq!(field.set(vec![single(1), single(1)]), twice);
        assert_eq!(field.set(vec![single(1), together(&[2, 1])]), twice);
        assert_eq!(field.assign(1, Some(together(&[3, 3])), None), twice);
        assert_eq!(field.add(vec![together(&[2, 1])]), twice);
        assert_eq!(listed(&field), [(1, Some(0))]);
        // Added again, a driver stays as they are.
        field.add(vec![single(1), single(2)]).unwrap();
        assert_eq!(listed(&field), [(1, Some(0)), (2, Some(1))]);
    }

    #[test]
    fn a_new_list_keeps_the_lanes_of_those_who_stay() {
        let mut field = of(3, &[1, 2, 3]);
        field.set([4, 3, 1].map(single).into()).unwrap();
        assert_eq!(listed(&field), [(4, Some(1)), (3, Some(2)), (1, Some(0))]);
        field.reorder(1, 0).unwrap();
        field.reorder(4, 99).unwrap();
        assert_eq!(listed(&field), [(1, Some(0)), (3, Some(2)), (4, Some(1))]);
        assert_eq!(field.reorder(9, 0), Err(SessionError::UnknownDriver));
    }

    #[test]
    fn who_is_placed_changes_places_and_may_wait() {
        let mut field = of(2, &[1, 2, 3]);
        field.place(3, Some(0)).unwrap();
        assert_eq!(listed(&field), [(1, None), (2, Some(1)), (3, Some(0))]);
        field.place(2, None).unwrap();
        assert_eq!(on_lanes(&field), [Some(3), None]);
        assert_eq!(field.place(2, Some(2)), Err(SessionError::UnknownLane));
        assert_eq!(field.place(9, None), Err(SessionError::UnknownDriver));
        assert_eq!(
            field.assign(2, Some(single(1)), None),
            Err(SessionError::UnknownLane)
        );
    }

    #[test]
    fn another_track_keeps_the_field_and_the_lanes_it_has() {
        let mut field = of(4, &[1, 2, 3]);
        field.set_lanes(2);
        assert_eq!(listed(&field), [(1, Some(0)), (2, Some(1)), (3, None)]);
        field.set_lanes(4);
        assert_eq!(listed(&field), [(1, Some(0)), (2, Some(1)), (3, Some(2))]);
        // Who waited gets a lane once there is one.
        let mut field = of(2, &[1, 2, 3]);
        field.set_lanes(3);
        assert_eq!(on_lanes(&field), [Some(1), Some(2), Some(3)]);
        // And no lane stays free while someone's own is not there.
        let mut field = Field::new(4);
        field.assign(0, Some(single(1)), None).unwrap();
        field.assign(3, Some(single(2)), None).unwrap();
        field.set_lanes(2);
        assert_eq!(on_lanes(&field), [Some(1), Some(2)]);
    }

    #[test]
    fn the_lanes_of_an_older_version_become_the_field() {
        let entry = |id: i64| LaneEntry::from(single(id));
        let lanes = vec![
            entry(4),
            LaneEntry {
                car: Some(car(7)),
                ..LaneEntry::default()
            },
            // The same driver on a second lane, with a car.
            LaneEntry {
                car: Some(car(8)),
                ..entry(4)
            },
            entry(2),
            // A lane the track does not have.
            entry(9),
        ];
        let field = Field::of_lanes(lanes, 4);
        assert_eq!(listed(&field), [(4, Some(0)), (2, Some(3))]);
        assert_eq!(field.lane_entries()[1].car, Some(car(7)));
        assert_eq!(field.lane_entries()[2].car, Some(car(8)));
        assert_eq!(field.waiting().count(), 0);
    }

    #[test]
    fn a_fresh_copy_keeps_the_lanes_also_of_a_team_whose_starter_is_gone() {
        let mut field = Field::new(3);
        field
            .set(vec![together(&[1, 2]), single(3), single(4), single(5)])
            .unwrap();
        // 1 and 3 were deleted.
        field.refresh(vec![single(2), single(4), single(5)], Vec::new());
        assert_eq!(listed(&field), [(2, Some(0)), (4, Some(2)), (5, None)]);
    }
}
