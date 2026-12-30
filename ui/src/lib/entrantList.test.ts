import { describe, expect, it } from 'vitest';
import type { Car, Driver, Team } from './api';
import { changeList, entriesOf, presentOf, togglePresence } from './entrantList';
import type { Roster } from './field';
import { driverRef } from './testDrivers';

const roster = {
  drivers: ['Anna', 'Bert', 'Cleo', 'Dora'].map((name, id) => ({
    ...driverRef(id + 1, name),
    guest: false,
    preferred_car: null,
  })) as unknown as Driver[],
  teams: [{ id: 4, name: 'Night Owls', members: [2, 3] }] as unknown as Team[],
  cars: [{ id: 7, name: 'Red Comet' }] as unknown as Car[],
} satisfies Roster;

const owls = { driver: 2, car: null, team: 4, co_drivers: [3] };

describe('a list of drivers in a form', () => {
  it('names the drivers, cars and teams, without those deleted', () => {
    const [anna, team, ...rest] = entriesOf(
      [{ driver: 1, car: 7 }, owls, { driver: 9, car: null }],
      roster,
    );
    expect(anna).toMatchObject({ driver: { name: 'Anna' }, car: { name: 'Red Comet' } });
    expect(anna.team).toBeNull();
    expect(team.team?.name).toBe('Night Owls');
    expect(team.drivers.map((driver) => driver.name)).toEqual(['Bert', 'Cleo']);
    expect(rest).toEqual([]);
  });

  it('is changed by the commands of the list in setup', () => {
    const list = changeList([{ driver: 1, car: 7 }], {
      type: 'add_entrants',
      entrants: [{ driver: 1, car: null }, owls],
    });
    expect(list).toEqual([{ driver: 1, car: 7 }, owls]);
    expect(changeList(list, { type: 'remove_entrant', driver: 2 })).toEqual([list[0]]);
    expect(changeList(list, { type: 'set_entrants', entrants: [] })).toEqual([]);
    // Anything else is not about the list.
    expect(changeList(list, { type: 'start' })).toBe(list);
  });

  it('leaves out who is absent, and a team with nobody there', () => {
    const list = [{ driver: 1, car: 7 }, owls];
    expect(presentOf(list, [])).toEqual(list);
    expect(presentOf(list, [1])).toEqual([owls]);
    // The team starts with who is there.
    expect(presentOf(list, [2])).toEqual([list[0], { ...owls, driver: 3, co_drivers: [] }]);
    expect(presentOf(list, [2, 3])).toEqual([list[0]]);
  });

  it('ticks a driver or a whole team', () => {
    expect(togglePresence([], [1], false)).toEqual([1]);
    expect(togglePresence([1, 2], [2, 3], false)).toEqual([1, 2, 3]);
    expect(togglePresence([1, 2, 3], [2, 3], true)).toEqual([1]);
  });
});
