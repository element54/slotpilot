import { describe, expect, it } from 'vitest';
import {
  ariaSort,
  matchesSearch,
  nextSort,
  opensRow,
  sortRows,
  tableRows,
  type Column,
} from './table';

interface Row {
  name: string;
  laps: number | null;
  note?: string;
}

const columns: Column<Row>[] = [
  { id: 'name', label: 'Name', sort: (row) => row.name },
  { id: 'laps', label: 'Laps', sort: (row) => row.laps, numeric: true },
  { id: 'note', label: 'Note', text: (row) => row.note ?? '' },
];

const rows: Row[] = [
  { name: 'Zoe', laps: 12, note: 'fast' },
  { name: 'anna', laps: null },
  { name: 'Ärni', laps: 3, note: 'Rookie' },
  { name: 'Bert', laps: 12 },
];

const names = (list: Row[]) => list.map((row) => row.name);

describe('nextSort', () => {
  it('sorts ascending first, then descending, then as given', () => {
    const first = nextSort(null, 'name');
    expect(first).toEqual({ column: 'name', direction: 'asc' });
    const second = nextSort(first, 'name');
    expect(second).toEqual({ column: 'name', direction: 'desc' });
    expect(nextSort(second, 'name')).toBeNull();
  });

  it('starts ascending on another column', () => {
    expect(nextSort({ column: 'name', direction: 'desc' }, 'laps')).toEqual({
      column: 'laps',
      direction: 'asc',
    });
  });
});

describe('sortRows', () => {
  it('keeps the order without a sort', () => {
    expect(names(sortRows(rows, columns, null, 'de'))).toEqual(['Zoe', 'anna', 'Ärni', 'Bert']);
  });

  it('sorts text by the language, ignoring case', () => {
    expect(names(sortRows(rows, columns, { column: 'name', direction: 'asc' }, 'de'))).toEqual([
      'anna',
      'Ärni',
      'Bert',
      'Zoe',
    ]);
  });

  it('sorts numbers by value, keeps ties in order and puts empty values last', () => {
    expect(names(sortRows(rows, columns, { column: 'laps', direction: 'asc' }, 'de'))).toEqual([
      'Ärni',
      'Zoe',
      'Bert',
      'anna',
    ]);
    expect(names(sortRows(rows, columns, { column: 'laps', direction: 'desc' }, 'de'))).toEqual([
      'Zoe',
      'Bert',
      'Ärni',
      'anna',
    ]);
  });

  it('ignores a sort by a column that cannot sort or does not exist', () => {
    expect(names(sortRows(rows, columns, { column: 'note', direction: 'asc' }, 'de'))).toEqual(
      names(rows),
    );
    expect(names(sortRows(rows, columns, { column: 'gone', direction: 'asc' }, 'de'))).toEqual(
      names(rows),
    );
  });

  it('does not change the rows given', () => {
    const copy = [...rows];
    sortRows(rows, columns, { column: 'name', direction: 'asc' }, 'de');
    expect(rows).toEqual(copy);
  });
});

describe('matchesSearch', () => {
  it('matches everything for an empty search', () => {
    expect(matchesSearch(rows[1], columns, '  ')).toBe(true);
  });

  it('finds text in any column, ignoring case', () => {
    expect(matchesSearch(rows[2], columns, 'rookie')).toBe(true);
    expect(matchesSearch(rows[0], columns, '12')).toBe(true);
    expect(matchesSearch(rows[0], columns, 'slow')).toBe(false);
  });

  it('needs every word somewhere in the row', () => {
    expect(matchesSearch(rows[0], columns, 'zoe fast')).toBe(true);
    expect(matchesSearch(rows[0], columns, 'zoe rookie')).toBe(false);
  });

  it('ignores accents', () => {
    expect(matchesSearch(rows[2], columns, 'arni')).toBe(true);
  });
});

describe('tableRows', () => {
  it('filters, then sorts', () => {
    expect(
      names(tableRows(rows, columns, { column: 'name', direction: 'desc' }, '12', 'de')),
    ).toEqual(['Zoe', 'Bert']);
  });
});

describe('ariaSort', () => {
  it('says how a column is sorted', () => {
    expect(ariaSort({ column: 'name', direction: 'asc' }, 'name')).toBe('ascending');
    expect(ariaSort({ column: 'name', direction: 'desc' }, 'name')).toBe('descending');
    expect(ariaSort({ column: 'name', direction: 'asc' }, 'laps')).toBe('none');
    expect(ariaSort(null, 'laps')).toBe('none');
  });
});

describe('opensRow', () => {
  /** A click's target inside a row: the elements from the one clicked up
   * to the cell, each as the selector it matches (`a[href]`, `button`). */
  function target(...chain: string[]) {
    return {
      closest(selectors: string) {
        const wanted = selectors.split(',').map((selector) => selector.trim());
        return chain.find((element) => wanted.includes(element)) ?? null;
      },
    };
  }

  const plain = { button: 0, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false };

  it('opens on a plain click on text in a cell', () => {
    expect(opensRow(plain, target('span', 'td'), '')).toBe(true);
    expect(opensRow(plain, target('td'), '')).toBe(true);
  });

  it('leaves links, buttons and fields in the row their own click', () => {
    for (const own of ['a[href]', 'button', 'input', 'select', 'textarea', 'label', 'summary']) {
      expect(opensRow(plain, target('svg', own, 'td'), '')).toBe(false);
    }
  });

  it('does not open while text is being selected', () => {
    expect(opensRow(plain, target('td'), 'Zoe')).toBe(false);
  });

  it('leaves other buttons and held keys to the browser', () => {
    expect(opensRow({ ...plain, button: 1 }, target('td'), '')).toBe(false);
    for (const key of ['ctrlKey', 'metaKey', 'shiftKey', 'altKey'] as const) {
      expect(opensRow({ ...plain, [key]: true }, target('td'), '')).toBe(false);
    }
  });

  it('opens when the target is no element', () => {
    expect(opensRow(plain, null, '')).toBe(true);
  });
});
