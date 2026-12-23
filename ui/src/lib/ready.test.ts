import { describe, expect, it } from 'vitest';
import { allReady, holdingStart, readyState, waitingLanes } from './ready';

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
