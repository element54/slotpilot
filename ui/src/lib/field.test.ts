import { describe, expect, it } from 'vitest';
import type { Car, Driver, Team } from './api';
import {
  entrantFor,
  freeLane,
  leftOutNotice,
  pickOnLane,
  waitingForLane,
  waitingOf,
  wholeClub,
  type Roster,
} from './field';
import { translate, type MessageKey, type Params } from './i18n';
import type { FieldEntry } from './protocol';
import { driverRef } from './testDrivers';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);
const [anna, bert, cleo, dora] = ['Anna', 'Bert', 'Cleo', 'Dora'].map((name, id) =>
  driverRef(id + 1, name),
);
const roster = {
  drivers: [
    { ...anna, guest: false, preferred_car: null },
    { ...bert, guest: false, preferred_car: 7 },
    { ...cleo, guest: true, preferred_car: null },
    { ...dora, guest: false, preferred_car: 9 },
  ] as unknown as Driver[],
  teams: [{ id: 4, name: 'Night Owls', members: [2, 3] }] as unknown as Team[],
  cars: [{ id: 7, name: 'Red Comet' }] as unknown as Car[],
} satisfies Roster;

const entry = (driver: typeof anna, lane: number | null, more: object = {}) =>
  ({ driver, lane, car: null, team: null, drivers: [], ...more }) as unknown as FieldEntry;
const nobody = { driver: null, car: 5, team: null, co_drivers: [] };

describe('the field', () => {
  it('tells who waits and which lane is free', () => {
    const field = [entry(anna, 1), entry(bert, null), entry(cleo, 0)];
    expect(waitingOf(field)).toEqual([field[1]]);
    expect(freeLane(field, 2)).toBeNull();
    expect(freeLane(field, 3)).toBe(2);
    expect(freeLane([], 0)).toBeNull();
  });

  it('has nobody waiting for a lane where everyone drives in turn', () => {
    const field = [entry(anna, 0), entry(bert, null)];
    const waiting = (kind: string, more: object = {}) =>
      waitingForLane(
        { kind, meeting: null, qualifying: { lane: null, plan: null }, ...more } as never,
        field,
      );
    expect(waiting('practice')).toEqual([field[1]]);
    expect(waiting('race')).toEqual([field[1]]);
    expect(waiting('race', { meeting: { heats: [] } })).toEqual([]);
    expect(waiting('qualifying', { qualifying: { lane: null, plan: { runs: [] } } })).toEqual([]);
    // The heats of the race profile are there in a practice, too.
    expect(waiting('practice', { meeting: { heats: [] } })).toEqual([field[1]]);
  });

  it('changes places with who is in it already', () => {
    const field = [entry(anna, 0), entry(bert, 1), entry(cleo, null)];
    const place = (driver: number) => ({ type: 'place_entrant', driver, lane: 0 });
    expect(pickOnLane(0, nobody, 'driver:2', field, roster)).toEqual(place(2));
    expect(pickOnLane(0, nobody, 'waiting:3', field, roster)).toEqual(place(3));
    const team = entry(bert, null, { team: { id: 4, name: 'Night Owls' }, drivers: [bert, cleo] });
    expect(pickOnLane(0, nobody, 'team:4', [team], roster)).toEqual(place(2));
  });

  it('puts anyone else on the lane with its car, or the one they brought', () => {
    const assign = { type: 'assign_lane', lane: 0, team: null, co_drivers: [] };
    const empty = { ...nobody, car: null };
    expect(pickOnLane(0, nobody, 'driver:2', [], roster)).toEqual({ ...assign, driver: 2, car: 5 });
    expect(pickOnLane(0, empty, 'driver:2', [], roster)).toEqual({ ...assign, driver: 2, car: 7 });
    expect(pickOnLane(0, nobody, '', [], roster)).toEqual({ ...assign, driver: null, car: 5 });
    // The first driver of a team is taken out of it, not the team moved.
    const team = entry(bert, 1, { team: { id: null, name: 'Bert, Cleo' }, drivers: [bert, cleo] });
    expect(pickOnLane(0, nobody, 'driver:2', [team], roster)).toMatchObject({ driver: 2, car: 5 });
  });

  it('adds a driver with the car they brought, if it is still there, or a team', () => {
    expect(entrantFor('driver:2', roster)).toEqual({ driver: 2, car: 7 });
    expect(entrantFor('driver:4', roster)).toEqual({ driver: 4, car: null });
    expect(entrantFor('team:4', roster)).toEqual({
      driver: 2,
      car: null,
      team: 4,
      co_drivers: [3],
    });
    expect(entrantFor('', roster)).toBeNull();
  });

  it('takes the whole club without guests and who is in it', () => {
    expect(wholeClub([entry(anna, 0)], roster)).toEqual([
      { driver: 2, car: 7 },
      { driver: 4, car: null },
    ]);
    const all = [entry(anna, 0), entry(bert, 1), entry(dora, null)];
    expect(wholeClub(all, roster)).toEqual([]);
  });

  it('says who would be left out, and that heats help in a race', () => {
    const left = [entry(anna, null), entry(bert, null)];
    const race = leftOutNotice({ kind: 'race', drivers_without_lane: left }, t);
    expect(race).toContain('Anna, Bert');
    expect(race).toContain('heats');
    const mini = leftOutNotice({ kind: 'mini', drivers_without_lane: left }, t);
    expect(mini).toContain('Anna, Bert');
    expect(mini).not.toContain('heats');
    expect(leftOutNotice({ kind: 'race' }, t)).toBeNull();
  });
});
