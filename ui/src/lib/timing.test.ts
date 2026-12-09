import { describe, expect, it } from 'vitest';
import type { ResultEntry } from './api';
import {
  bestOfAll,
  formatModelSpeed,
  formatTopSpeed,
  hasTiming,
  speedOf,
  timingSummary,
} from './timing';

function entry(lapTiming: ResultEntry['lap_timing']): ResultEntry {
  return {
    position: 1,
    lane: 1,
    driver: null,
    car: null,
    laps: 3,
    time_s: null,
    best_lap_s: null,
    penalty_s: 0,
    finished: false,
    heats: null,
    lap_times_s: [],
    lap_timing: lapTiming,
  };
}

describe('speeds', () => {
  it('are the model’s own or scaled up by the car’s scale', () => {
    expect(speedOf(4, null)).toEqual({ kmh: 14.4, scaled: false });
    expect(speedOf(4, 32).scaled).toBe(true);
    expect(speedOf(4, 32).kmh).toBeCloseTo(460.8);
    expect(formatModelSpeed(4)).toBe('14.4');
    expect(formatTopSpeed(4_000, 32)).toBe('461');
    expect(formatTopSpeed(4_000, null)).toBe('14.4');
  });
});

describe('timingSummary', () => {
  it('sums up the best sectors, the ideal lap and the top speed', () => {
    const summary = timingSummary(
      entry([
        { lap: 1, sectors_s: [1.5, null, 1.2], top_speed_m_s: 4 },
        { lap: 2, sectors_s: [1.6, 1.4, 1.1] },
        { lap: 3, top_speed_m_s: 4.5 },
      ]),
    );
    expect(summary).toEqual({
      sectors: 3,
      bestSectors: [1.5, 1.4, 1.1],
      idealLap: 4,
      topSpeed: { speed: 4.5, lap: 3 },
    });
  });

  it('has no ideal lap while a sector was never timed', () => {
    const summary = timingSummary(entry([{ lap: 1, sectors_s: [1.5, null] }]));
    expect(summary?.bestSectors).toEqual([1.5, null]);
    expect(summary?.idealLap).toBeNull();
    expect(summary?.topSpeed).toBeNull();
  });

  it('is nothing without anything measured', () => {
    expect(timingSummary(entry(undefined))).toBeNull();
    expect(timingSummary(entry([]))).toBeNull();
    expect(hasTiming([entry(undefined)])).toBe(false);
    expect(hasTiming([entry(undefined), entry([{ lap: 1, top_speed_m_s: 3 }])])).toBe(true);
  });
});

describe('bestOfAll', () => {
  it('takes the best of each sector over the entries', () => {
    expect(
      bestOfAll([
        entry([{ lap: 1, sectors_s: [1.5, 2.0] }]),
        entry([{ lap: 1, sectors_s: [1.4, null, 3.0] }]),
        entry(undefined),
      ]),
    ).toEqual([1.4, 2.0, 3.0]);
    expect(bestOfAll([])).toEqual([]);
  });
});
