import { describe, expect, it } from 'vitest';
import { translate, type MessageKey, type Params } from '../i18n';
import type { PracticeStanding, Snapshot, Standing } from '../protocol';
import { driverRef } from '../testDrivers';
import { bestLapRows } from '../blocks/bestLaps';
import { lanesOfEveryone, practiceOpen, withEveryone } from './practice';
import { fastestOfRun, fastestTimeOf, rowsOf } from './standings';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const lane = (id: number | null) => ({
  name: null,
  color: '#3b82f6',
  driver: id === null ? null : driverRef(id, `Driver ${id}`),
  car: null,
  team: null,
  drivers: [],
});
const row = (lane: number, laps: number, best: number | null) =>
  ({ lane, laps, best_lap_ms: best, last_lap_ms: best }) as unknown as Standing;
const entry = (
  id: number | null,
  on: number | null,
  laps: number,
  best: number | null,
  bestLane = 0,
): PracticeStanding => ({
  driver: id === null ? null : driverRef(id, `Driver ${id}`),
  car: null,
  team: null,
  on_lane: on,
  laps,
  last_lap_ms: best,
  best_lap_ms: best,
  lane: bestLane,
  finished: false,
});

/** Drivers 1 and 3 on the lanes; 2 was the fastest and waits. */
const snapshot = {
  kind: 'practice',
  state: 'running',
  elapsed_ms: 60_000,
  track: { lanes: [lane(3), lane(1)] },
  standings: [row(1, 5, 4_000), row(0, 2, 4_200)],
  practice: {
    ranking: 'best_lap',
    time_limit_ms: null,
    standings: [entry(2, null, 7, 3_900, 1), entry(1, 1, 5, 4_000), entry(3, 0, 2, 4_200)],
  },
} as unknown as Snapshot;
const unchanged = { ...snapshot, practice: { ...snapshot.practice, standings: [] } };

describe('a practice whose drivers take turns', () => {
  it('has everyone in its lists, who waits without a colour', () => {
    const everyone = withEveryone(snapshot);
    const lanes = lanesOfEveryone(snapshot, everyone, [0, 1]);
    const names = rowsOf(snapshot, lanes).map((row) => [
      row.position,
      everyone.track.lanes[row.lane].driver?.name,
      row.laps,
      row.fastest,
      everyone.track.lanes[row.lane].color,
    ]);
    expect(names).toEqual([
      [1, 'Driver 2', 7, true, 'transparent'],
      [2, 'Driver 1', 5, false, '#3b82f6'],
      [3, 'Driver 3', 2, false, '#3b82f6'],
    ]);
    expect(bestLapRows(everyone.standings, lanes).map((row) => row.ms)).toEqual([
      3_900, 4_000, 4_200,
    ]);
  });

  it('has only the lanes on a display of some lanes, with the place among all', () => {
    const lanes = lanesOfEveryone(snapshot, withEveryone(snapshot), [1]);
    expect(rowsOf(snapshot, lanes)).toMatchObject([{ lane: 1, position: 2, fastest: false }]);
    expect(fastestTimeOf(snapshot)).toBe(3_900);
    expect(fastestOfRun(snapshot, t)).toEqual({ name: 'Driver 2', lane: 1, ms: 3_900 });
  });

  it('changes nothing until the first driver changes', () => {
    expect(withEveryone(unchanged)).toBe(unchanged);
    expect(lanesOfEveryone(unchanged, unchanged, [0, 1])).toEqual([0, 1]);
    expect(fastestTimeOf(unchanged)).toBe(4_000);
    expect(fastestOfRun(unchanged, t)?.name).toBe('Driver 1');
  });

  it('names the lane of laps nobody drove', () => {
    const nobody = {
      ...snapshot,
      track: { lanes: [lane(null), lane(1)] },
      practice: {
        ...snapshot.practice,
        standings: [entry(null, 0, 2, 3_800), entry(1, 1, 5, 4_000)],
      },
    } as unknown as Snapshot;
    expect(fastestOfRun(nobody, t)?.name).toBe('Lane 1');
    expect(withEveryone(nobody).track.lanes).toHaveLength(2);
  });
});

describe('practiceOpen', () => {
  it('is while it is driven or paused, until its time is up', () => {
    const limited = (elapsed_ms: number, rest: Partial<Snapshot> = {}) => ({
      ...snapshot,
      elapsed_ms,
      practice: { ...snapshot.practice, time_limit_ms: 60_000 },
      ...rest,
    });
    expect(practiceOpen(snapshot)).toBe(true);
    expect(practiceOpen({ ...snapshot, state: 'paused' })).toBe(true);
    expect(practiceOpen({ ...snapshot, state: 'over' })).toBe(false);
    expect(practiceOpen({ ...snapshot, kind: 'race' })).toBe(false);
    expect(practiceOpen(limited(59_999))).toBe(true);
    expect(practiceOpen(limited(60_000))).toBe(false);
  });
});
