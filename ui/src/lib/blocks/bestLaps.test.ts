import { describe, expect, it } from 'vitest';
import { bestLapRows, bestLapsColumns, fittingBestLaps, fittingGap } from './bestLaps';
import { standing } from './testing';

const standings = [
  standing(2, 9, { best_lap_ms: 5_200 }),
  standing(0, 9, { best_lap_ms: 4_900 }),
  standing(3, 8, { best_lap_ms: null }),
  standing(1, 8, { best_lap_ms: 5_200 }),
];

describe('the block best-laps', () => {
  it('lists the best laps fastest first, those without a time last', () => {
    expect(bestLapRows(standings, [0, 1, 2, 3])).toEqual([
      { lane: 0, place: 1, ms: 4_900, gap: null, fastest: true },
      { lane: 2, place: 2, ms: 5_200, gap: 300, fastest: false },
      { lane: 1, place: 2, ms: 5_200, gap: 300, fastest: false },
      { lane: 3, place: null, ms: null, gap: null, fastest: false },
    ]);
  });

  it('places the lanes shown among every lane', () => {
    expect(bestLapRows(standings, [1, 3])).toEqual([
      { lane: 1, place: 2, ms: 5_200, gap: 300, fastest: false },
      { lane: 3, place: null, ms: null, gap: null, fastest: false },
    ]);
  });

  it('has no place before the first lap time', () => {
    expect(bestLapRows([standing(0, 0), standing(1, 0)], [0, 1]).map((row) => row.place)).toEqual([
      null,
      null,
    ]);
  });
});

describe('the gap of the block best-laps in its field', () => {
  it('has the place, the lane, the name, the best lap and the gap if switched on', () => {
    expect(bestLapsColumns(true)).toEqual([2, 0.35, 'name', 4.6, 4.6]);
    expect(bestLapsColumns(false)).toEqual([2, 0.35, 'name', 4.6]);
  });

  it('leaves out the gap in a narrow field, for larger text', () => {
    // Beside the starter layout's lane cards on full HD.
    expect(fittingGap(true, 3, { width: 435, height: 830 }, 1.2)).toBe(false);
  });

  it('keeps the gap where the field is wide, and never shows it switched off', () => {
    expect(fittingGap(true, 3, { width: 1000, height: 400 }, 1)).toBe(true);
    expect(fittingGap(true, 8, { width: 1840, height: 300 }, 1.2)).toBe(true);
    expect(fittingGap(false, 3, { width: 1000, height: 400 }, 1)).toBe(false);
    // Until the field is measured.
    expect(fittingGap(true, 3, { width: 0, height: 0 }, 1)).toBe(true);
  });
});

describe('the best laps in two rows a line', () => {
  it('puts the times below the name in a tall, narrow field, for larger text', () => {
    // Beside the starter layout's lane cards on full HD.
    expect(fittingBestLaps(true, 3, { width: 435, height: 830 }, 1.2)).toEqual({
      gap: false,
      rows: 2,
    });
    expect(fittingBestLaps(false, 3, { width: 435, height: 830 }, 1.2).rows).toBe(2);
  });

  it('keeps one row a line where the field is wide or low', () => {
    expect(fittingBestLaps(true, 3, { width: 1000, height: 400 }, 1)).toEqual({
      gap: true,
      rows: 1,
    });
    expect(fittingBestLaps(true, 8, { width: 1840, height: 300 }, 1.2)).toEqual({
      gap: true,
      rows: 1,
    });
    expect(fittingBestLaps(true, 3, { width: 0, height: 0 }, 1)).toEqual({ gap: true, rows: 1 });
  });
});
