import { describe, expect, it } from 'vitest';
import { listSize, listTemplate } from './list';
import { columnHeading, fittingColumns, listColumns, shownColumns } from './standings';

const columnTemplate = (columns: Parameters<typeof listColumns>[0]) =>
  listTemplate(listColumns(columns));
const sizeOf = (columns: Parameters<typeof listColumns>[0], rows: number) =>
  listSize(listColumns(columns), rows);

describe('the block standings', () => {
  it('shows every column by default, the gap only in a race', () => {
    expect(shownColumns({}, 'race')).toEqual(['laps', 'last', 'best', 'gap']);
    expect(shownColumns({}, 'mini')).toEqual(['laps', 'last', 'best', 'gap']);
    expect(shownColumns({}, 'practice')).toEqual(['laps', 'last', 'best']);
    expect(shownColumns({}, 'qualifying')).toEqual(['laps', 'last', 'best']);
  });

  it('leaves out the columns switched off', () => {
    expect(shownColumns({ laps: false, best: false }, 'race')).toEqual(['last', 'gap']);
    expect(shownColumns({ laps: false, last: false, best: false, gap: false }, 'race')).toEqual([]);
  });

  it('lines the columns up after the place, the lane and the name', () => {
    expect(columnTemplate([])).toBe('2em 0.35em minmax(0, 1fr)');
    expect(columnTemplate(['laps', 'gap'])).toBe('2em 0.35em minmax(0, 1fr) 2.8em 6em');
  });

  it('is as wide as its columns and as high as its lines with the heading', () => {
    const narrow = sizeOf([], 2);
    const wide = sizeOf(['laps', 'last', 'best', 'gap'], 2);
    expect(wide.width).toBeCloseTo(narrow.width + 2.8 + 4.6 + 4.6 + 6 + 4 * 0.6);
    expect(narrow.height).toBeCloseTo(3 * 1.7);
    expect(sizeOf([], 8).height).toBeCloseTo(9 * 1.7);
    // A list without lanes keeps room for a line.
    expect(sizeOf([], 0).height).toBeCloseTo(2 * 1.7);
  });

  it('heads the gap as the spread in a consistency race', () => {
    expect(columnHeading('gap', false)).toBe('view.gap');
    expect(columnHeading('gap', true)).toBe('view.spread');
    expect(columnHeading('laps', true)).toBe('view.laps_short');
  });

  it('widens the laps for a metre lap, such as "123 + 47"', () => {
    expect(columnTemplate(['laps', 'gap'])).toBe('2em 0.35em minmax(0, 1fr) 2.8em 6em');
    expect(listTemplate(listColumns(['laps', 'gap'], true))).toBe(
      '2em 0.35em minmax(0, 1fr) 5em 6em',
    );
  });
});

describe('the columns of the standings that fit their field', () => {
  const all = ['laps', 'last', 'best', 'gap'] as const;
  const fitting = (
    area: { width: number; height: number },
    unit: number,
    lines = 3,
    shown: readonly ('laps' | 'last' | 'best' | 'gap')[] = all,
    kind: 'race' | 'practice' = 'race',
    metreLap = false,
  ) => fittingColumns(shown, kind, lines, metreLap, area, unit);

  it('leaves out the last and the best lap in a narrow field, for larger text', () => {
    // The starter layout's standings beside the lane cards on full HD.
    expect(fitting({ width: 435, height: 830 }, 1.2)).toEqual(['laps', 'gap']);
    expect(fitting({ width: 435, height: 830 }, 1.2, 8)).toEqual(['laps', 'gap']);
    // Upright on a phone.
    expect(fitting({ width: 358, height: 300 }, 1, 4)).toEqual(['laps', 'gap']);
  });

  it('keeps every column where the field is wide', () => {
    // A strip of eight drivers across the screen.
    expect(fitting({ width: 1840, height: 300 }, 1.2, 8)).toEqual([...all]);
    // Text of 24 design pixels or more is large enough with every column.
    expect(fitting({ width: 840, height: 640 }, 1)).toEqual([...all]);
  });

  it('leaves out only as many columns as make the text much larger', () => {
    // Eight lines as high as the room allows: without the last lap the
    // text is as large as it gets.
    expect(fitting({ width: 540, height: 340 }, 1, 8)).toEqual(['laps', 'best', 'gap']);
  });

  it('keeps the best lap outside a race, which ranks practice and qualifying', () => {
    const practice = ['laps', 'last', 'best'] as const;
    expect(fitting({ width: 435, height: 830 }, 1.2, 3, practice, 'practice')).toEqual(['best']);
    expect(fitting({ width: 1840, height: 300 }, 1.2, 3, practice, 'practice')).toEqual([
      ...practice,
    ]);
  });

  it('never shows a column switched off', () => {
    expect(fitting({ width: 435, height: 830 }, 1.2, 3, ['last', 'gap'])).toEqual(['gap']);
    expect(fitting({ width: 435, height: 830 }, 1.2, 3, ['gap'])).toEqual(['gap']);
    expect(fitting({ width: 435, height: 830 }, 1.2, 3, [])).toEqual([]);
  });

  it('keeps the laps with a metre lap, wider', () => {
    expect(fitting({ width: 435, height: 830 }, 1.2, 3, all, 'race', true)).toEqual([
      'laps',
      'gap',
    ]);
    expect(fitting({ width: 1840, height: 300 }, 1.2, 8, all, 'race', true)).toEqual([...all]);
  });

  it('counts in the design pixels of the layout', () => {
    expect(fitting({ width: 1080, height: 680 }, 2, 8)).toEqual(
      fitting({ width: 540, height: 340 }, 1, 8),
    );
  });

  it('shows every column until its field is measured', () => {
    expect(fitting({ width: 0, height: 0 }, 1)).toEqual([...all]);
  });
});
