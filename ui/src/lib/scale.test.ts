import { describe, expect, it } from 'vitest';
import { formatScale, validScale } from './scale';

describe('scale', () => {
  it('accepts whole denominators from 1 to 1000', () => {
    expect([1, 32, 1000].map(validScale)).toEqual([true, true, true]);
    expect([0, 1001, 24.5, Number.NaN].map(validScale)).toEqual([false, false, false, false]);
  });

  it('is written as 1:n', () => {
    expect(formatScale(32)).toBe('1:32');
  });
});
