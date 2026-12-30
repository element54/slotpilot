import { describe, expect, it } from 'vitest';
import type { ResultEntry, Team } from './api';
import type { DriverRef, Lane, Standing } from './protocol';
import {
  addDriver,
  changeBadge,
  changeIn,
  assignmentOf,
  choiceOf,
  choose,
  crewOf,
  driverName,
  entryLabel,
  entryName,
  entryOrLane,
  isTeam,
  lapsPerDriver,
  removeDriver,
  startWith,
  winnerLabel,
  withPreferredCar,
  type Assignment,
} from './teams';
import { translate, type MessageKey, type Params } from './i18n';
import { driverRef } from './testDrivers';

const driver = (id: number): DriverRef => driverRef(id, `Driver ${id}`);

const lane = (patch: Partial<Lane>): Lane => ({
  name: null,
  color: '#000000',
  driver: null,
  car: null,
  team: null,
  drivers: [],
  refuel: 'start_finish',
  length_cm: null,
  scale: null,
  ...patch,
});

const teams: Team[] = [
  {
    id: 4,
    name: 'Racers',
    short_name: 'RAC',
    spoken_name: null,
    members: [2, 1, 3],
    melody: null,
    connected: false,
  },
];

const single: Assignment = { driver: 1, car: 9, team: null, co_drivers: [] };

describe('driverName', () => {
  it('names a driver of the list by id, a dash if not there', () => {
    const drivers = [driver(1), driver(2)];
    expect(driverName(drivers, 2)).toBe(drivers[1].name);
    expect(driverName(drivers, 9)).toBe('–');
  });
});

describe('assignmentOf', () => {
  it('reads a single driver and a team from the snapshot', () => {
    expect(
      assignmentOf(
        lane({ driver: driver(1), car: { id: 9, name: 'GT', scale: null, photo: null } }),
      ),
    ).toEqual(single);
    const team = lane({
      driver: driver(2),
      team: { id: 4, name: 'Racers', short_name: 'RAC', spoken_name: null, melody: null },
      drivers: [driver(2), driver(1)],
    });
    expect(assignmentOf(team)).toEqual({ driver: 2, car: null, team: 4, co_drivers: [1] });
  });
});

describe('choose', () => {
  it('brings a team with its drivers in order and keeps the car', () => {
    const chosen = choose(single, 'team:4', teams);
    expect(chosen).toEqual({ driver: 2, car: 9, team: 4, co_drivers: [1, 3] });
    expect(choiceOf(chosen)).toBe('team:4');
    expect(isTeam(chosen)).toBe(true);
  });

  it('puts a single driver or nobody on the lane', () => {
    const team: Assignment = { driver: 2, car: 9, team: 4, co_drivers: [1] };
    expect(choose(team, 'driver:5', teams)).toEqual({
      driver: 5,
      car: 9,
      team: null,
      co_drivers: [],
    });
    expect(choose(team, '', teams)).toEqual({ driver: null, car: 9, team: null, co_drivers: [] });
    expect(choiceOf(choose(team, '', teams))).toBe('');
    expect(isTeam(single)).toBe(false);
  });
});

describe('withPreferredCar', () => {
  const drivers = [
    { id: 1, preferred_car: 9 },
    { id: 2, preferred_car: null },
    { id: 3, preferred_car: 40 },
  ];
  const cars = [{ id: 9 }, { id: 10 }];
  const lane = (driver: number | null, car: number | null): Assignment => ({
    driver,
    car,
    team: null,
    co_drivers: [],
  });

  it('puts the car of the driver on a lane without one', () => {
    expect(withPreferredCar(lane(1, null), drivers, cars)).toEqual(lane(1, 9));
  });

  it('keeps a car chosen, and leaves it to race control without an own car', () => {
    expect(withPreferredCar(lane(1, 10), drivers, cars)).toEqual(lane(1, 10));
    expect(withPreferredCar(lane(2, null), drivers, cars)).toEqual(lane(2, null));
    expect(withPreferredCar(lane(null, null), drivers, cars)).toEqual(lane(null, null));
  });

  it('ignores a car that is gone', () => {
    expect(withPreferredCar(lane(3, null), drivers, cars)).toEqual(lane(3, null));
  });
});

describe('drivers of a lane', () => {
  it('adds drivers to make a team without saving one', () => {
    const two = addDriver(single, 2);
    expect(two).toEqual({ driver: 1, car: 9, team: null, co_drivers: [2] });
    expect(isTeam(two)).toBe(true);
    expect(addDriver(two, 2)).toBe(two);
    expect(addDriver({ ...single, driver: null }, 3).driver).toBe(3);
  });

  it('lets the next driver start when the starter is taken off', () => {
    const three = { driver: 1, car: null, team: null, co_drivers: [2, 3] };
    expect(removeDriver(three, 1)).toEqual({ driver: 2, car: null, team: null, co_drivers: [3] });
    expect(removeDriver(three, 3).co_drivers).toEqual([2]);
    expect(isTeam(removeDriver(removeDriver(three, 3), 2))).toBe(false);
  });

  it('chooses who starts without changing the order of the others', () => {
    const three = { driver: 1, car: null, team: 4, co_drivers: [2, 3] };
    expect(crewOf(startWith(three, 3))).toEqual([3, 1, 2]);
    expect(startWith(three, 9)).toBe(three);
  });
});

const entry = (patch: Partial<ResultEntry>): ResultEntry => ({
  position: 1,
  lane: 1,
  driver: { id: 1, name: 'Anna', short_name: 'ANN' },
  car: null,
  laps: 3,
  time_s: 12,
  best_lap_s: 3.8,
  penalty_s: 0,
  finished: true,
  heats: null,
  lap_times_s: [4.1, 3.8, 4.0],
  ...patch,
});

describe('team results', () => {
  const bea = { id: 2, name: 'Bea', short_name: 'BEA' };
  const team = entry({
    team: { id: 4, name: 'Racers', short_name: 'RAC' },
    drivers: [{ id: 1, name: 'Anna', short_name: 'ANN' }, bea],
    lap_drivers: [1, 2, 2],
  });

  it('names the team, else the driver', () => {
    expect(entryName(team)).toBe('Racers');
    expect(entryName(entry({}))).toBe('Anna');
    expect(entryName(entry({ driver: null }))).toBeNull();
  });

  it('counts the laps each driver completed', () => {
    expect(lapsPerDriver(team).map((row) => [row.driver.name, row.laps])).toEqual([
      ['Anna', 1],
      ['Bea', 2],
    ]);
    expect(lapsPerDriver(entry({}))).toEqual([]);
  });
});

describe('planned changes', () => {
  const t = (key: string, params?: Record<string, string | number>) =>
    `${key}${params ? JSON.stringify(params) : ''}`;

  it('says whole minutes as minutes, else seconds', () => {
    expect(changeIn(60, t as never)).toBe('announce.in_one_minute');
    expect(changeIn(120, t as never)).toBe('announce.in_minutes{"minutes":2}');
    expect(changeIn(90, t as never)).toBe('announce.in_seconds{"seconds":90}');
    expect(changeIn(30, t as never)).toBe('announce.in_seconds{"seconds":30}');
  });

  it('shows a planned change as a badge', () => {
    const standing = {
      next_change: {
        driver: driverRef(2, 'Bea'),
        in_ms: 61_000,
      },
    } as Standing;
    expect(changeBadge(standing, t as never)).toBe('race.next_change{"time":"1:01","name":"Bea"}');
    expect(changeBadge({ next_change: null } as Standing, t as never)).toBeNull();
    expect(changeBadge({} as Standing, t as never)).toBeNull();
  });
});

describe('a driver nobody knows', () => {
  const t = (key: MessageKey, params?: Params) => translate('en', key, params);
  const nobody = { driver: null, lane: 2 } as ResultEntry;
  const crew = {
    ...nobody,
    team: { name: 'Racers', short_name: 'RAC' },
    drivers: [],
  } as ResultEntry;

  it('is called so in tables, unless a team drove', () => {
    expect(entryLabel(nobody, t)).toBe('Unknown');
    expect(entryLabel(crew, t)).toBe('Racers');
  });

  it('is called by the lane where one drove here, not in an imported result', () => {
    expect(entryOrLane(nobody, 'Lane 2', false, t)).toBe('Lane 2');
    expect(entryOrLane(nobody, 'Lane 2', true, t)).toBe('Unknown');
    expect(entryOrLane({ ...nobody, lane: null }, 'Lane 2', false, t)).toBe('Unknown');
    expect(entryOrLane(crew, 'Lane 2', true, t)).toBe('Racers');
  });

  it('is called so as the winner, but not of a run without entries', () => {
    const row = { winner: null, entries: 3 };
    expect(winnerLabel(row, t)).toBe('Unknown');
    expect(winnerLabel({ ...row, winner_team: 'Racers' }, t)).toBe('Racers');
    expect(winnerLabel({ ...row, entries: 0 }, t)).toBe('');
  });
});
