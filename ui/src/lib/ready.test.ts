import { describe, expect, it } from 'vitest';
import { translate } from './i18n';
import type { Snapshot } from './protocol';
import { allReady, holdingStart, readyRows, readyState, waitingLanes } from './ready';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const ready = { lanes: [0, 2, 3], ready: [2], required: true };

describe('ready', () => {
  it('tells each lane asked whether it is ready', () => {
    expect([0, 1, 2, 3].map((lane) => readyState(ready, lane))).toEqual([
      'waiting',
      null,
      'ready',
      'waiting',
    ]);
    expect(readyState(undefined, 0)).toBeNull();
  });

  it('lists the lanes still waiting', () => {
    expect(waitingLanes(ready)).toEqual([0, 3]);
    expect(waitingLanes(null)).toEqual([]);
    expect(allReady(ready)).toBe(false);
    expect(allReady({ ...ready, ready: [0, 2, 3] })).toBe(true);
    expect(allReady(null)).toBe(false);
  });

  it('holds the start back only where the race profile says so', () => {
    expect(holdingStart({ ready })).toEqual([0, 3]);
    expect(holdingStart({ ready: { ...ready, required: false } })).toEqual([]);
    expect(holdingStart({})).toEqual([]);
  });
});

describe('readyRows', () => {
  const driver = (id: number, name: string) => ({ id, name }) as never;
  const lanes = [
    { name: 'Inside', driver: { name: 'Anna' } },
    { name: null, driver: null },
    { name: null, driver: { name: 'Cleo' } },
  ];

  it('names each lane asked with its driver', () => {
    const snapshot = {
      ready: { lanes: [0, 2], ready: [2], required: false },
      track: { lanes },
      meeting: null,
    } as unknown as Snapshot;
    expect(readyRows(snapshot, t)).toEqual([
      { lane: 0, name: 'Inside', driver: 'Anna', ready: false },
      { lane: 2, name: 'Lane 3', driver: 'Cleo', ready: true },
    ]);
    expect(readyRows({ ...snapshot, ready: undefined }, t)).toEqual([]);
  });

  it('names a team lane by its team', () => {
    const snapshot = {
      ready: { lanes: [0, 2], ready: [], required: false },
      track: { lanes: [{ ...lanes[0], team: { id: 4, name: 'Red Arrows' } }, ...lanes.slice(1)] },
      meeting: null,
    } as unknown as Snapshot;
    expect(readyRows(snapshot, t).map((row) => row.driver)).toEqual(['Red Arrows', 'Cleo']);
  });

  it('names the drivers of the next heat in a race in heats', () => {
    const entrant = (id: number, name: string) => ({
      driver: driver(id, name),
      car: null,
      team: null,
      drivers: [],
    });
    const snapshot = {
      ready: { lanes: [0, 1], ready: [], required: true },
      track: { lanes },
      meeting: {
        current_heat: 1,
        entrants: [entrant(1, 'Anna'), entrant(2, 'Bert'), entrant(3, 'Cleo')],
        heats: [
          { driven: true, round: 'heats', seats: [{ lane: 0, driver: 1, fuel: null }] },
          {
            driven: false,
            round: 'heats',
            seats: [
              { lane: 0, driver: 3, fuel: null },
              { lane: 1, driver: 2, fuel: null },
            ],
          },
        ],
      },
    } as unknown as Snapshot;
    expect(readyRows(snapshot, t).map((row) => row.driver)).toEqual(['Cleo', 'Bert']);
    // In setup the service names no current heat: the first is next.
    const setup = {
      ...snapshot,
      state: 'setup',
      meeting: { ...snapshot.meeting, current_heat: null },
    } as unknown as Snapshot;
    expect(readyRows(setup, t).map((row) => row.driver)).toEqual(['Anna', null]);
  });
});
