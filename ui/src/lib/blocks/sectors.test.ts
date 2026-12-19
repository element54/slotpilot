import { describe, expect, it } from 'vitest';
import { followSectors, sectorRows, sectorsRun, sectorTimes } from './sectors';
import { standing } from './testing';
import type { Standing } from '../protocol';

const clock = (splits: (number | null)[], last_whole = true) => ({
  lap_clock: { running_ms: 1_000, splits_ms: splits, last_whole },
});

describe('the sector times of a lap', () => {
  it('are the differences of its splits, one not timed missing', () => {
    expect(sectorTimes([1_500, 3_200])).toEqual([1_500, 1_700]);
    expect(sectorTimes([null, 3_200, 4_000])).toEqual([null, null, 800]);
    expect(sectorTimes([])).toEqual([]);
  });

  it('end with the last sector up to start/finish once the lap is done', () => {
    expect(sectorTimes([1_500, 3_200], 5_000)).toEqual([1_500, 1_700, 1_800]);
    expect(sectorTimes([1_500, null], 5_000)).toEqual([1_500, null, null]);
    expect(sectorTimes([1_500], null)).toEqual([1_500, null]);
  });

  it('are told as driven in practice and qualifying only', () => {
    expect(sectorsRun('practice')).toBe(true);
    expect(sectorsRun('qualifying')).toBe(true);
    expect(sectorsRun('race')).toBe(false);
    expect(sectorsRun('mini')).toBe(false);
  });
});

describe('what the block sectors keeps', () => {
  it('tells the sectors of a lap done from the splits seen of it', () => {
    let seen = followSectors({}, [standing(0, 3, clock([1_500, 3_200]))]);
    expect(seen[0]).toEqual({ laps: 3, splits: [1_500, 3_200], last: [] });
    seen = followSectors(seen, [standing(0, 4, { last_lap_ms: 5_000, ...clock([]) })]);
    expect(seen[0].last).toEqual([1_500, 1_700, 1_800]);
    // It stays while the lap under way goes on.
    seen = followSectors(seen, [standing(0, 4, clock([1_400]))]);
    expect(seen[0].last).toEqual([1_500, 1_700, 1_800]);
  });

  it('starts afresh after a lap not timed whole, a jump, or without a lap under way', () => {
    const seen = followSectors({}, [standing(0, 3, clock([1_500, 3_200]))]);
    expect(
      followSectors(seen, [standing(0, 4, { last_lap_ms: 5_000, ...clock([], false) })])[0].last,
    ).toEqual([]);
    expect(
      followSectors(seen, [standing(0, 6, { last_lap_ms: 5_000, ...clock([]) })])[0].last,
    ).toEqual([]);
    expect(followSectors(seen, [standing(0, 3)])).toEqual({});
  });
});

describe('the lines of the block sectors', () => {
  const standings: Standing[] = [
    standing(1, 5, { best_sectors_ms: [1_400, 1_600, 1_900], ...clock([1_350]) }),
    standing(0, 5, { best_sectors_ms: [1_500, 1_700, 1_800], ...clock([1_450, 3_200]) }),
  ];
  const seen = { 1: { laps: 5, splits: [1_350], last: [1_500, 1_650, 2_000] } };

  it('has as many sectors as any lane shown, before the first none', () => {
    expect(sectorRows(standings, [0, 1], seen).count).toBe(3);
    expect(sectorRows([standing(0, 0, clock([]))], [0], {}).count).toBe(0);
  });

  it('shows the lap under way, the lap before faded where it is not yet driven', () => {
    const { rows } = sectorRows(standings, [0, 1], seen);
    expect(rows.map((row) => row.lane)).toEqual([1, 0]);
    expect(rows[0].cells).toEqual([
      { ms: 1_350, before: false, mark: 'fastest' },
      { ms: 1_650, before: true, mark: null },
      { ms: 2_000, before: true, mark: null },
    ]);
    expect(rows[1].cells).toEqual([
      { ms: 1_450, before: false, mark: 'personal' },
      { ms: 1_750, before: false, mark: null },
      { ms: null, before: true, mark: null },
    ]);
  });

  it('marks nothing before the first best lap', () => {
    const { rows } = sectorRows([standing(0, 1, clock([1_450, 3_200]))], [0], {});
    expect(rows[0].cells.map((cell) => cell.mark)).toEqual([null, null, null]);
  });

  it("marks the sectors of the best laps that are the best of every lane's", () => {
    const { rows } = sectorRows(standings, [0], seen);
    expect(rows.map((row) => row.lane)).toEqual([0]);
    expect(rows[0].best.map((cell) => [cell.ms, cell.mark])).toEqual([
      [1_500, null],
      [1_700, null],
      [1_800, 'fastest'],
    ]);
  });
});
