import { describe, expect, it } from 'vitest';
import { arcPath, dialPoint, ticksPath } from './dial';

describe('dialPoint', () => {
  it('measures angles clockwise from twelve o’clock', () => {
    expect(dialPoint(100, 100, 50, 0)).toEqual([100, 50]);
    expect(dialPoint(100, 100, 50, 90)).toEqual([150, 100]);
    expect(dialPoint(100, 100, 50, -90)).toEqual([50, 100]);
    expect(dialPoint(100, 100, 50, 180)).toEqual([100, 150]);
  });
});

describe('arcPath', () => {
  it('draws clockwise from the first angle to the second', () => {
    expect(arcPath(100, 100, 50, -90, 0)).toBe('M50 100A50 50 0 0 1 100 50');
  });

  it('takes the large arc for more than half a circle', () => {
    expect(arcPath(100, 100, 50, -135, 135)).toMatch(/A50 50 0 1 1 /);
  });

  it('draws nothing for an empty or reversed range', () => {
    expect(arcPath(100, 100, 50, 10, 10)).toBe('');
    expect(arcPath(100, 100, 50, 20, 10)).toBe('');
  });
});

describe('ticksPath', () => {
  it('draws one stroke per tick, both ends included', () => {
    const path = ticksPath(100, 100, 40, 50, -90, 90, 2);
    expect(path).toBe('M60 100L50 100M100 60L100 50M140 100L150 100');
  });
});
