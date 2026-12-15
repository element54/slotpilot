import { describe, expect, it } from 'vitest';
import { outlierPercentValid, slowestCounted } from './resultSettings';

describe('the threshold for outliers', () => {
  it('is a whole number from 1 to 1000', () => {
    for (const percent of [1, 50, 1000]) expect(outlierPercentValid(percent)).toBe(true);
    for (const percent of [0, 1001, 2.5, -5, null, Number.NaN]) {
      expect(outlierPercentValid(percent)).toBe(false);
    }
  });

  it('gives the slowest lap still counted', () => {
    expect(slowestCounted(8_000, 50)).toBe(12_000);
    expect(slowestCounted(8_000, 25)).toBe(10_000);
  });
});
