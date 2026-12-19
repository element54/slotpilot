import { describe, expect, it } from 'vitest';
import { bestLapRows } from './bestLaps';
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
