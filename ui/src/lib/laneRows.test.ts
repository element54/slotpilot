import { describe, expect, it } from 'vitest';
import { translate } from './i18n';
import { crewNames, laneRows } from './laneRows';
import type { Snapshot } from './protocol';
import { driverRef } from './testDrivers';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const lane = (name: string | null, driver: string | null) => ({
  name,
  color: '#ff0000',
  driver: driver === null ? null : driverRef(1, driver),
  drivers: [],
  team: null,
  car: null,
});

const snapshot = (more: object = {}) =>
  ({
    track: { lanes: [lane('Inside', 'Anna'), lane(null, null), lane(null, 'Cleo')] },
    standings: [{ lane: 2, fuel: null }],
    ...more,
  }) as unknown as Snapshot;

describe('laneRows', () => {
  it('has a row for every lane, also without a driver', () => {
    const rows = laneRows(snapshot(), t);
    expect(rows.map((row) => row.name)).toEqual(['Inside', 'Lane 2', 'Lane 3']);
    expect(rows.map((row) => row.entry.driver?.name ?? null)).toEqual(['Anna', null, 'Cleo']);
    expect(rows.every((row) => row.ready === null && row.gap === null && row.fuel === null)).toBe(
      true,
    );
  });

  it('says of the lanes asked whether they are ready', () => {
    const rows = laneRows(snapshot({ ready: { lanes: [0, 2], ready: [2], required: false } }), t);
    expect(rows.map((row) => row.ready)).toEqual([false, null, true]);
  });

  it('gives the lanes of a pursuit race their start gap', () => {
    const gap = { lane: 2, gap_ms: 1_420, best_ms: 6_611 };
    const rows = laneRows(snapshot({ pursuit_preview: [gap] }), t);
    expect(rows.map((row) => row.gap)).toEqual([null, null, gap]);
  });

  it('shows what a tank holds already in setup', () => {
    const fuel = { percent: 60, refuelling: false, max_percent: null };
    const rows = laneRows(snapshot({ standings: [{ lane: 0, fuel }] }), t);
    expect(rows.map((row) => row.fuel)).toEqual([fuel, null, null]);
  });
});

describe('crewNames', () => {
  const [anna, bert, cleo] = ['Anna', 'Bert', 'Cleo'].map((name, id) => driverRef(id, name));

  it('names the driver who starts first', () => {
    expect(crewNames({ driver: bert, drivers: [anna, bert, cleo] })).toEqual([
      'Bert',
      'Anna',
      'Cleo',
    ]);
  });

  it('is empty for a single driver', () => {
    expect(crewNames({ driver: anna, drivers: [] })).toEqual([]);
  });
});
