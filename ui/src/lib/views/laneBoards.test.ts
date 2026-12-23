import { describe, expect, it } from 'vitest';
import {
  boardContent,
  boardGrid,
  boardRowNames,
  boardRows,
  captionShare,
  recentCount,
  splitRows,
  textShare,
  type BoardContent,
} from './laneBoards';
import type { ViewRow } from './standings';

const none: BoardContent = {
  gap: false,
  ghost: false,
  fuel: false,
  tires: false,
  penalty: false,
  pits: false,
  change: false,
};
const race: BoardContent = {
  ...none,
  gap: true,
  fuel: true,
  tires: true,
  penalty: true,
  pits: true,
};

const row = (changes: Partial<ViewRow> = {}) =>
  ({
    fuel: null,
    tires: null,
    pit_stops: 0,
    pit_stops_open: null,
    next_change: null,
    ...changes,
  }) as ViewRow;

describe('boardContent', () => {
  it('has in practice neither gap nor penalties', () => {
    expect(boardContent({ kind: 'practice' }, [row()], false)).toEqual(none);
    expect(boardContent({ kind: 'practice' }, [row()], true).ghost).toBe(true);
  });

  it('has the penalties of a race and of qualifying before the first is given', () => {
    expect(boardContent({ kind: 'race' }, [row()], false)).toEqual({
      ...none,
      gap: true,
      penalty: true,
    });
    expect(boardContent({ kind: 'qualifying' }, [row()], false)).toEqual({
      ...none,
      penalty: true,
    });
  });

  it('has a value on every board as soon as one lane uses it', () => {
    const fuel = { percent: 50 } as ViewRow['fuel'];
    const shown = boardContent({ kind: 'race' }, [row(), row({ fuel })], false);
    expect(shown).toMatchObject({ fuel: true, tires: false, pits: true });
    expect(boardContent({ kind: 'race' }, [row(), row({ pit_stops: 1 })], false).pits).toBe(true);
    expect(boardContent({ kind: 'race' }, [row({ pit_stops_open: 0 })], false).pits).toBe(true);
    const next_change = { in_ms: 1 } as ViewRow['next_change'];
    expect(boardContent({ kind: 'race' }, [row(), row({ next_change })], false).change).toBe(true);
  });
});

describe('boardRows', () => {
  it('keeps only the rows the run uses', () => {
    expect(boardRows(none, false)).toEqual([
      'title',
      'position',
      'time',
      'now',
      'laps',
      'best',
      'recent',
      'driver',
      'car',
    ]);
    const all = { ...race, ghost: true, change: true };
    expect(boardRows(all, true)).toEqual([...boardRowNames]);
  });

  it('gives the gap and the pit stops a row of their own only on narrow boards', () => {
    expect(boardRows(race, false)).not.toContain('gap');
    expect(boardRows(race, true)).toContain('gap');
    expect(boardRows(race, false)).not.toContain('pits');
    expect(boardRows(race, true)).toContain('pits');
    expect(boardRows(none, true)).not.toContain('gap');
  });

  it('splits a board before the best lap, losing no row', () => {
    const rows = boardRows(race, false);
    const [left, right] = splitRows(rows);
    expect([...left, ...right]).toEqual(rows);
    expect(right[0]).toBe('best');
  });
});

describe('boardGrid', () => {
  const wide = (lanes: number, content = race) => boardGrid(lanes, 1884, 840, 18, content);
  const upright = (lanes: number, content = race) => boardGrid(lanes, 1044, 1700, 18, content);

  it('puts the lanes side by side on a wide screen, one lane in two halves', () => {
    expect(wide(1)).toMatchObject({ columns: 1, rows: 1, split: true });
    for (const lanes of [2, 3, 4, 5, 6, 8]) {
      expect(wide(lanes), String(lanes)).toMatchObject({ columns: lanes, rows: 1, split: false });
    }
  });

  it('is narrow from six lanes on, with a recent lap less', () => {
    expect(wide(5).narrow).toBe(false);
    expect(wide(6).narrow).toBe(true);
    expect(recentCount(false)).toBe(4);
    expect(recentCount(true)).toBe(3);
  });

  it('uses the height of an upright screen', () => {
    expect(upright(1)).toMatchObject({ columns: 1, rows: 1, split: false });
    expect(upright(4)).toMatchObject({ columns: 2, rows: 2 });
    expect(upright(8).rows).toBeGreaterThan(1);
  });

  it('draws no board larger than its cell, up to 16 lanes', () => {
    for (let lanes = 1; lanes <= 16; lanes++) {
      for (const [width, height] of [
        [1884, 840],
        [1044, 1700],
        [600, 300],
      ]) {
        const grid = boardGrid(lanes, width, height, 18, { ...race, ghost: true, change: true });
        const least = (grid.narrow ? 285 : 410) * (grid.split ? 2 : 1) * grid.unit;
        expect(grid.columns * grid.rows).toBeGreaterThanOrEqual(lanes);
        expect(least * grid.columns).toBeLessThanOrEqual(width);
        expect(grid.unit).toBeGreaterThan(0);
      }
    }
  });

  it('has a size before its field is measured', () => {
    expect(boardGrid(4, 0, 0, 0, race)).toEqual(wide(4));
  });
});

describe('textShare', () => {
  it('sets a longer text smaller, a shorter one never larger', () => {
    expect(textShare('7.312', 6)).toBe(1);
    expect(textShare('1:04.6433', 6)).toBeCloseTo(6 / 9);
    expect(textShare('', 6)).toBe(1);
  });
});

describe('captionShare', () => {
  it('sets a caption longer than its row smaller', () => {
    expect(captionShare('time', 'Rundenzeit', false)).toBe(1);
    expect(captionShare('change', 'Wechsel', false)).toBeLessThan(0.9);
  });
});
