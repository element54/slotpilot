import { describe, expect, it } from 'vitest';
import type { ResultEntry, Team } from './api';
import type { DriverRef, Lane, Standing } from './protocol';
import {
  addDriver,
  changeBadge,
  changeIn,
  countdown,
  assignmentOf,
  choiceOf,
  choose,
  crewOf,
  driverName,
  entryName,
  isTeam,
  lapDriver,
  lapsPerDriver,
  removeDriver,
  startWith,
  type Assignment,
} from './teams';

const driver = (id: number): DriverRef => ({
  id,
  name: `Driver ${id}`,
  short_name: 'DRV',
  spoken_name: null,
  photo: null,
});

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
  { id: 4, name: 'Racers', short_name: 'RAC', spoken_name: null, members: [2, 1, 3] },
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
      team: { id: 4, name: 'Racers', short_name: 'RAC', spoken_name: null },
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

  it('knows who completed each lap', () => {
    expect(lapDriver(team, 1)).toEqual(bea);
    expect(lapDriver(team, 0)?.name).toBe('Anna');
    expect(lapDriver(entry({}), 2)?.name).toBe('Anna');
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

  it('counts down in minutes and seconds, rounded up', () => {
    expect(countdown(62_000)).toBe('1:02');
    expect(countdown(2_100)).toBe('0:03');
    expect(countdown(0)).toBe('0:00');
    expect(countdown(-50)).toBe('0:00');
  });

  it('shows a planned change as a badge', () => {
    const standing = {
      next_change: {
        driver: { id: 2, name: 'Bea', short_name: 'BEA', spoken_name: null, photo: null },
        in_ms: 61_000,
      },
    } as Standing;
    expect(changeBadge(standing, t as never)).toBe('race.next_change{"time":"1:01","name":"Bea"}');
    expect(changeBadge({ next_change: null } as Standing, t as never)).toBeNull();
    expect(changeBadge({} as Standing, t as never)).toBeNull();
  });
});
