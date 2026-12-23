import { describe, expect, it } from 'vitest';
import type { Snapshot } from './protocol';
import { formFits, raceForm, runMark, sameRun } from './raceForm';
import { driverRef } from './testDrivers';

const [anna, bert, cleo] = ['Anna', 'Bert', 'Cleo'].map((name, id) => driverRef(id + 1, name));

const snapshot = (more: object = {}) =>
  ({
    elapsed_ms: 10_000,
    track: { lanes: [{ driver: anna }, { driver: bert }] },
    standings: [
      { lane: 0, laps: 4 },
      { lane: 1, laps: 3 },
    ],
    meeting: null,
    ...more,
  }) as unknown as Snapshot;

describe('the form beside the standings', () => {
  const form = raceForm('penalty', 1, snapshot());

  it('stays with its driver when places change', () => {
    const passed = snapshot({
      standings: [
        { lane: 1, laps: 5 },
        { lane: 0, laps: 4 },
      ],
    });
    expect(formFits(form, passed)).toBe(true);
  });

  it('goes with its lane, its driver and its heat', () => {
    expect(formFits(form, snapshot({ standings: [{ lane: 0, laps: 4 }] }))).toBe(false);
    const other = { lanes: [{ driver: anna }, { driver: cleo }] };
    expect(formFits(form, snapshot({ track: other }))).toBe(false);
    const inHeat = raceForm('correction', 1, snapshot({ meeting: { shown_heat: 0 } }));
    expect(formFits(inHeat, snapshot({ meeting: { shown_heat: 0 } }))).toBe(true);
    expect(formFits(inHeat, snapshot({ meeting: { shown_heat: 1 } }))).toBe(false);
  });

  it('stays with a team that changes drivers', () => {
    const team = (at: typeof bert) => ({
      lanes: [
        { driver: anna },
        { driver: at, drivers: [bert, cleo], team: { id: 4, name: 'Owls' } },
      ],
    });
    const open = raceForm('penalty', 1, snapshot({ track: team(bert) }));
    expect(formFits(open, snapshot({ track: team(cleo) }))).toBe(true);
  });

  it('tells a restarted run from the one before', () => {
    const before = runMark(snapshot());
    expect(before).toEqual({ elapsedMs: 10_000, laps: 7 });
    expect(sameRun(before, { elapsedMs: 10_100, laps: 7 })).toBe(true);
    // A corrected lap; the clock at 0 once a heat is over.
    expect(sameRun(before, { elapsedMs: 10_100, laps: 6 })).toBe(true);
    expect(sameRun(before, { elapsedMs: 0, laps: 7 })).toBe(true);
    expect(sameRun(before, { elapsedMs: 0, laps: 0 })).toBe(false);
    expect(sameRun(before, { elapsedMs: 5_000, laps: 2 })).toBe(false);
    expect(sameRun({ elapsedMs: 900, laps: 0 }, { elapsedMs: 0, laps: 0 })).toBe(false);
  });
});
