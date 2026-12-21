import { describe, expect, it } from 'vitest';
import { lapsWithMetreLap, metreLapLanes, metreLapMarks } from './metreLaps';

describe('the metre lap entry', () => {
  it('asks for every lane with a driver', () => {
    const lanes = [{ driver: { id: 1 } }, { driver: null }, { driver: { id: 3 } }];
    expect(metreLapLanes(lanes)).toEqual([0, 2]);
  });

  it('asks for every lane while none has a driver', () => {
    expect(metreLapLanes([{ driver: null }, { driver: null }])).toEqual([0, 1]);
  });

  it('takes whole numbers from 0, an empty field as 0', () => {
    expect(metreLapMarks(['12', '', ' 7 '], 3)).toEqual([12, 0, 7]);
    expect(metreLapMarks(['12'], 3)).toEqual([12, 0, 0]);
    expect(metreLapMarks(['100000'], 1)).toEqual([100000]);
  });

  it('refuses what is no whole number from 0', () => {
    for (const bad of ['-1', '1.5', 'abc', '1e3']) {
      expect(metreLapMarks([bad], 1), bad).toBeNull();
    }
  });
});

describe('laps with the metre lap', () => {
  it('add the marks to the laps once entered', () => {
    expect(lapsWithMetreLap(123, 47)).toBe('123 + 47');
    expect(lapsWithMetreLap(123, 0)).toBe('123 + 0');
    expect(lapsWithMetreLap(123, undefined)).toBe('123');
    expect(lapsWithMetreLap(123, null)).toBe('123');
  });
});
