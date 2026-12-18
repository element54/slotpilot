import { describe, expect, it } from 'vitest';
import { fitPlan } from './fit';

describe('fitting a line of print', () => {
  it('keeps the size of a line that fits', () => {
    expect(fitPlan(100, 200, 0.45, 0.7)).toEqual({ scale: 1, wrap: false });
    expect(fitPlan(200, 200, 0.45, 0.7)).toEqual({ scale: 1, wrap: false });
  });

  it('makes a line that is too wide smaller until it fits', () => {
    expect(fitPlan(400, 200, 0.45, 0.7)).toEqual({ scale: 0.5, wrap: false });
  });

  it('wraps a line still too wide at the smallest size, a little larger again', () => {
    expect(fitPlan(1000, 200, 0.45, 0.7)).toEqual({ scale: 0.7, wrap: true });
  });

  it('wraps at the smallest size where it is told to', () => {
    expect(fitPlan(1000, 200, 0.5, 0.5)).toEqual({ scale: 0.5, wrap: true });
    // Never larger than the size itself, never smaller than the smallest.
    expect(fitPlan(1000, 200, 0.5, 1.5)).toEqual({ scale: 1, wrap: true });
    expect(fitPlan(1000, 200, 0.5, 0.2)).toEqual({ scale: 0.5, wrap: true });
  });

  it('leaves a line alone that has no width to measure', () => {
    expect(fitPlan(0, 200, 0.5, 0.5)).toEqual({ scale: 1, wrap: false });
    expect(fitPlan(100, 0, 0.5, 0.5)).toEqual({ scale: 1, wrap: false });
  });
});
