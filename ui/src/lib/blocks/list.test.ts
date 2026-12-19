import { describe, expect, it } from 'vitest';
import { listSize, listTemplate } from './list';

describe('the lists of the blocks', () => {
  it('lines up columns of fixed widths, the name taking what is left', () => {
    expect(listTemplate([2, 0.35, 'name', 4.6])).toBe('2em 0.35em minmax(0, 1fr) 4.6em');
    expect(listTemplate(['name'])).toBe('minmax(0, 1fr)');
  });

  it('is as wide as its columns with the name at its least, and as high as its lines', () => {
    expect(listSize(['name'], 3)).toEqual({ width: 7, height: 4 * 1.7 });
    expect(listSize([2, 'name', 4.6], 1).width).toBeCloseTo(2 + 7 + 4.6 + 2 * 0.6);
    // A list without lines keeps room for one, below its heading.
    expect(listSize(['name'], 0).height).toBeCloseTo(2 * 1.7);
  });

  it('may give the name more room', () => {
    expect(listSize(['name', 4], 1, 14).width).toBeCloseTo(14 + 4 + 0.6);
  });
});
