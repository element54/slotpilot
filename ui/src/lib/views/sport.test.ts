import { describe, expect, it } from 'vitest';
import {
  DIAL_END,
  DIAL_START,
  fuelAngle,
  goodBand,
  lapAngle,
  lapDigits,
  lapScale,
  readoutSize,
  scaleLabels,
  slowBand,
} from './sport';

describe('lapScale', () => {
  it('spans the laps around the fastest lap in round steps', () => {
    // The draft: a fastest lap of 5.874 s on a dial from 5 to 8 s.
    expect(lapScale(5_874)).toEqual({ min_ms: 5_000, step_ms: 500, steps: 6 });
  });

  it('uses finer steps for short laps and coarser ones for long laps', () => {
    expect(lapScale(2_500)).toEqual({ min_ms: 2_200, step_ms: 200, steps: 6 });
    expect(lapScale(14_200)).toEqual({ min_ms: 12_000, step_ms: 1_000, steps: 6 });
  });

  it('reaches well above the fastest lap', () => {
    for (const fastest of [1_234, 3_999, 6_000, 9_876, 25_000, 61_000]) {
      const scale = lapScale(fastest);
      expect(scale.min_ms).toBeLessThanOrEqual(fastest);
      expect(scale.min_ms + scale.steps * scale.step_ms).toBeGreaterThanOrEqual(fastest * 1.25);
    }
  });

  it('has a scale before the first lap time', () => {
    expect(lapScale(null)).toEqual({ min_ms: 5_000, step_ms: 500, steps: 6 });
  });
});

describe('scaleLabels', () => {
  it('writes the seconds of each major tick without trailing zeros', () => {
    expect(scaleLabels(lapScale(5_874))).toEqual(['5', '5.5', '6', '6.5', '7', '7.5', '8']);
    expect(scaleLabels({ min_ms: 2_250, step_ms: 250, steps: 2 })).toEqual(['2.25', '2.5', '2.75']);
  });
});

describe('lapAngle', () => {
  const scale = lapScale(5_874);

  it('turns the needle from the start of the dial to its end', () => {
    expect(lapAngle(5_000, scale)).toBe(DIAL_START);
    expect(lapAngle(8_000, scale)).toBe(DIAL_END);
    expect(lapAngle(6_500, scale)).toBe(0);
  });

  it('stops at the ends, e.g. for a refuelling lap', () => {
    expect(lapAngle(30_000, scale)).toBe(DIAL_END);
    expect(lapAngle(1_000, scale)).toBe(DIAL_START);
  });

  it('rests at the start without a lap', () => {
    expect(lapAngle(null, scale)).toBe(DIAL_START);
  });
});

describe('bands', () => {
  it('marks laps close to the personal best as good', () => {
    expect(goodBand(6_000)).toEqual({ from_ms: 6_000, to_ms: 6_180 });
    expect(goodBand(null)).toBeNull();
  });

  it('marks laps far slower than the personal best as slow, up to the end of the dial', () => {
    const scale = lapScale(5_874);
    expect(slowBand(6_000, scale)).toEqual({ from_ms: 6_900, to_ms: 8_000 });
    expect(slowBand(7_500, scale)).toBeNull();
    expect(slowBand(null, scale)).toBeNull();
  });
});

describe('fuelAngle', () => {
  it('turns from empty on the left to full on the right', () => {
    expect(fuelAngle(0)).toBe(-90);
    expect(fuelAngle(50)).toBe(0);
    expect(fuelAngle(100)).toBe(90);
    expect(fuelAngle(120)).toBe(90);
  });
});

describe('readoutSize', () => {
  it('is large and shrinks for times too long for the dial', () => {
    expect(readoutSize('5.123')).toBe(64);
    expect(readoutSize('12.345')).toBe(64);
    expect(readoutSize('1:02.345')).toBeLessThan(50);
    // The digits are 0.6 as wide as they are high.
    expect(readoutSize('1:02.345') * 0.6 * 8).toBeLessThanOrEqual(232);
  });
});

describe('lapDigits', () => {
  it('shows at least two digits, as many as the target has', () => {
    expect(lapDigits(23, 40)).toEqual(['2', '3']);
    expect(lapDigits(5, null)).toEqual(['0', '5']);
    expect(lapDigits(7, 120)).toEqual(['0', '0', '7']);
    expect(lapDigits(123, null)).toEqual(['1', '2', '3']);
  });
});
