import { describe, expect, it } from 'vitest';
import {
  fittingChoice,
  fittingRows,
  listRoom,
  listSize,
  listTemplate,
  listText,
  spanningName,
} from './list';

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

  it('has text as large as lets it fit its room, at most 40 design pixels', () => {
    // 7 em wide and 4 lines of 1.7 em high.
    expect(listText(['name'], 3, { width: 110, height: 1000 }, 1)).toBeCloseTo(70 / 7);
    expect(listText(['name'], 3, { width: 1000, height: 108 }, 1)).toBeCloseTo(68 / 6.8);
    expect(listText(['name'], 3, { width: 1000, height: 1000 }, 1)).toBe(40);
    expect(listText(['name'], 3, { width: 1000, height: 1000 }, 1.5)).toBe(60);
  });

  it('may have lines of two rows, the name above the numbers', () => {
    // A heading and three lines of two rows.
    expect(listSize(['name', 4], 3, 7, 2).height).toBeCloseTo(7 * 1.7);
    expect(listText(['name'], 3, { width: 1000, height: 159 }, 1, { rows: 2 })).toBeCloseTo(
      119 / 11.9,
    );
    expect(listText(['name', 4], 1, { width: 140, height: 1000 }, 1, { name: 14 })).toBeCloseTo(
      100 / 18.6,
    );
  });

  it('gives the name of two rows the room the numbers below it leave', () => {
    // The name spans the numbers, so it needs only what they leave of 7 em.
    expect(spanningName([2, 0.35, 'name', 4.6])).toBeCloseTo(7 - 4.6 - 0.6);
    expect(spanningName([2, 0.35, 'name', 2.8, 6])).toBe(0);
    expect(spanningName([2, 'name'])).toBe(7);
    expect(spanningName(['name', 4], 14)).toBeCloseTo(14 - 4.6);
  });
});

describe('the columns of a list that fit its field', () => {
  // The text of each choice, in CSS pixels.
  const sizes: Record<string, number> = { all: 20, some: 26, few: 28 };
  const choose = (unit = 1, text = sizes) =>
    fittingChoice(['all', 'some', 'few'], (choice) => text[choice], unit);

  it('keeps every column where the text is large enough with all', () => {
    expect(choose(1, { all: 24, some: 30, few: 40 })).toBe('all');
    expect(choose(2, { all: 48, some: 60, few: 80 })).toBe('all');
  });

  it('leaves out as few as keep the text nearly as large as it gets', () => {
    // At least 85 % of 28 px.
    expect(choose()).toBe('some');
    expect(choose(1, { all: 23.9, some: 23.9, few: 28.2 })).toBe('few');
    expect(choose(1, { all: 10, some: 10, few: 11 })).toBe('all');
  });

  it('counts in design pixels', () => {
    expect(choose(2, { all: 40, some: 52, few: 56 })).toBe('some');
  });
});

describe('the rows of a list', () => {
  const form = (one: number, two: number, unit = 1) =>
    fittingRows((rows) => ({ choice: `${rows} rows`, text: rows === 1 ? one : two }), unit);

  it('takes two rows a line only where their text is clearly larger', () => {
    expect(form(20, 25)).toEqual({ choice: '2 rows', rows: 2 });
    expect(form(20, 24.9)).toEqual({ choice: '1 rows', rows: 1 });
    expect(form(20, 10)).toEqual({ choice: '1 rows', rows: 1 });
  });

  it('keeps one row where its text is large enough', () => {
    // 24 design pixels.
    expect(form(24, 40)).toEqual({ choice: '1 rows', rows: 1 });
    expect(form(23.9, 40)).toEqual({ choice: '2 rows', rows: 2 });
    expect(form(40, 60, 2)).toEqual({ choice: '2 rows', rows: 2 });
    expect(form(48, 80, 2)).toEqual({ choice: '1 rows', rows: 1 });
  });

  it('keeps one row until the field is measured', () => {
    expect(form(0, 0)).toEqual({ choice: '1 rows', rows: 1 });
  });
});
