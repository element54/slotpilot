import { describe, expect, it } from 'vitest';
import { listSize, listTemplate } from './list';
import { columnHeading, listColumns, shownColumns } from './standings';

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
    expect(columnTemplate(['laps', 'gap'])).toBe('2em 0.35em minmax(0, 1fr) 2.8em 5.4em');
  });

  it('is as wide as its columns and as high as its lines with the heading', () => {
    const narrow = sizeOf([], 2);
    const wide = sizeOf(['laps', 'last', 'best', 'gap'], 2);
    expect(wide.width).toBeCloseTo(narrow.width + 2.8 + 4.6 + 4.6 + 5.4 + 4 * 0.6);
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
});
