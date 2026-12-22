import { describe, expect, it } from 'vitest';
import { listRoom, listSize, listTemplate, listText } from './list';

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

  it('has the room of its box, without the padding in design pixels', () => {
    expect(listRoom({ width: 400, height: 300 }, 1)).toEqual({ width: 360, height: 260 });
    expect(listRoom({ width: 400, height: 300 }, 2)).toEqual({ width: 320, height: 220 });
    // A field not measured yet has no room.
    expect(listRoom({ width: 0, height: 0 }, 1)).toEqual({ width: 0, height: 0 });
  });

  it('has text as large as lets it fit its room, at most 28 design pixels', () => {
    // 7 em wide and 4 lines of 1.7 em high.
    expect(listText(['name'], 3, { width: 110, height: 1000 }, 1)).toBeCloseTo(70 / 7);
    expect(listText(['name'], 3, { width: 1000, height: 108 }, 1)).toBeCloseTo(68 / 6.8);
    expect(listText(['name'], 3, { width: 1000, height: 1000 }, 1)).toBe(28);
    expect(listText(['name'], 3, { width: 1000, height: 1000 }, 1.5)).toBe(42);
  });

  it('has larger text when it grows with its field, at most 40 design pixels', () => {
    expect(listText(['name'], 3, { width: 1000, height: 1000 }, 1, true)).toBe(40);
    expect(listText(['name'], 3, { width: 110, height: 1000 }, 1, true)).toBeCloseTo(10);
  });
});
