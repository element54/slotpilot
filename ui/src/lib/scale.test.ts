import { describe, expect, it } from 'vitest';
import { formatScale, offeredScales, scaleFromText, validScale } from './scale';

describe('scale', () => {
  it('accepts whole denominators from 1 to 1000', () => {
    expect([1, 32, 1000].map(validScale)).toEqual([true, true, true]);
    expect([0, 1001, 24.5, Number.NaN].map(validScale)).toEqual([false, false, false, false]);
  });

  it('is written as 1:n', () => {
    expect(formatScale(32)).toBe('1:32');
  });
});

describe('offeredScales', () => {
  it('offers the common scales without cars', () => {
    expect(offeredScales()).toEqual([24, 32, 43, 64]);
  });

  it('adds the cars’ scales once each, sorted, leaving out none and invalid ones', () => {
    expect(offeredScales([32, 87, null, 1, 87, 0, 2.5, 1001, 24])).toEqual([1, 24, 32, 43, 64, 87]);
  });
});

describe('scaleFromText', () => {
  it('reads the denominator alone or after 1:', () => {
    expect(scaleFromText('32')).toBe(32);
    expect(scaleFromText('1:32')).toBe(32);
    expect(scaleFromText(' 1 : 43 ')).toBe(43);
    expect(scaleFromText('1:1')).toBe(1);
    expect(scaleFromText('1')).toBe(1);
  });

  it('means none for empty text', () => {
    expect(scaleFromText('')).toBeNull();
    expect(scaleFromText('   ')).toBeNull();
  });

  it('keeps numbers the validation rejects as they are', () => {
    expect(scaleFromText('24.5')).toBe(24.5);
    expect(scaleFromText('0')).toBe(0);
    expect(scaleFromText('1:2000')).toBe(2000);
  });

  it('gives NaN for text that is no number', () => {
    for (const text of ['abc', '1:', '1:x', '32a', '2:32', '1:32:5']) {
      expect(scaleFromText(text)).toBeNaN();
    }
  });
});
