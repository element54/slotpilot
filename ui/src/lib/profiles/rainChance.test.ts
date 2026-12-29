import { describe, expect, it } from 'vitest';
// Counted from the weather of 20 000 runs the race logic drew
// (crates/slotpilot-store/tests/rain_chances.rs).
import counted from '../../../../schemas/examples/rain-chances.json';
import { newRaceForm } from './race';
import { rainChance, rainChances } from './rainChance';

describe('the chance of rain', () => {
  it('is that of the race logic', () => {
    expect(counted.length).toBeGreaterThan(40);
    for (const { average_dry_s, warning_s, length_s, share } of counted) {
      const chance = rainChance(length_s, average_dry_s, warning_s);
      const told = `${length_s} s, dry ${average_dry_s} s, warning ${warning_s} s`;
      expect(Math.abs(chance - share), told).toBeLessThan(0.012);
      // What cannot happen or always does is exact.
      if (share === 0 || share === 1) expect(chance, told).toBeCloseTo(share, 2);
    }
  });

  const rainy = (change: Partial<ReturnType<typeof newRaceForm>> = {}) =>
    rainChances({ ...newRaceForm(), rain: true, ...change });

  it('is shown for the usual lengths, in a new profile', () => {
    expect(rainy()).toEqual([
      { minutes: 5, own: false, percent: 21 },
      { minutes: 10, own: false, percent: 39 },
      { minutes: 15, own: false, percent: 52 },
      { minutes: 30, own: false, percent: 78 },
    ]);
  });

  it("is shown for the profile's own length too, if it is a time", () => {
    const own = (durationMin: number | null) =>
      rainy({ mode: 'time', durationMin }).map(({ minutes, own }) => (own ? [minutes] : minutes));
    expect(own(12)).toEqual([5, 10, [12], 15, 30]);
    expect(own(1.5)).toEqual([[1.5], 5, 10, 15, 30]);
    expect(own(10)).toEqual([5, [10], 15, 30]);
    expect(own(null)).toEqual([5, 10, 15, 30]);
    expect(own(0)).toEqual([5, 10, 15, 30]);
    // A lap race has no length in minutes.
    expect(rainy({ mode: 'laps', durationMin: 12 })).toHaveLength(4);
    // Nor has a knock-out race of one run, which goes by its sections.
    expect(rainy({ mode: 'time', durationMin: 12, knockout: true })).toHaveLength(4);
  });

  it('says 0 and 100 % only where it is certain', () => {
    const percents = (change: Parameters<typeof rainy>[0]) =>
      rainy(change).map(({ percent }) => percent);
    expect(percents({ rainAverageDryMin: 1440 })[0]).toBe(1);
    expect(percents({ rainAverageDryMin: 2 })).toEqual([95, 99, 99, 99]);
    expect(percents({ rainAverageDryMin: 6, rainWarningS: 300, rainAverageMin: 6 })[0]).toBe(0);
    expect(percents({ rainAverageDryMin: 5, rainWarningS: 300, rainAverageMin: 5 })).toEqual([
      0, 100, 100, 100,
    ]);
  });

  it('waits for times that can be', () => {
    for (const change of [
      { rainAverageDryMin: null },
      { rainAverageDryMin: 0.5 },
      { rainAverageMin: 0.1 },
      { rainWarningS: null },
    ]) {
      expect(rainy(change).map(({ percent }) => percent)).toEqual([null, null, null, null]);
    }
    // The tires in the rain have nothing to do with it.
    expect(rainy({ tireChangeS: null })[0].percent).toBe(21);
  });
});
