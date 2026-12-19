// The common logic of list pages: columns that sort and a search over the
// rows. `DataTable.svelte` shows them.

/** A column of a table. */
export interface Column<T> {
  /** Unique within the table. */
  id: string;
  /** The heading; empty for a column without one (e.g. actions). */
  label: string;
  /** The value the column sorts by; without it the column does not sort.
   * Empty values (`null`) come last either way. */
  sort?: (row: T) => string | number | null;
  /** The text the search looks in; by default the sort value. */
  text?: (row: T) => string;
  /** Numbers: aligned to the end, in tabular figures. */
  numeric?: boolean;
}

type SortDirection = 'asc' | 'desc';

export interface Sort {
  column: string;
  direction: SortDirection;
}

/** The sort after a click on the heading of `column`: ascending, then
 * descending, then the order as given. */
export function nextSort(current: Sort | null, column: string): Sort | null {
  if (current?.column !== column) return { column, direction: 'asc' };
  return current.direction === 'asc' ? { column, direction: 'desc' } : null;
}

/** The heading's `aria-sort` for `column`. */
export function ariaSort(sort: Sort | null, column: string): 'ascending' | 'descending' | 'none' {
  if (sort?.column !== column) return 'none';
  return sort.direction === 'asc' ? 'ascending' : 'descending';
}

/** `rows` sorted as `sort` says (stable; a copy), or as given. */
export function sortRows<T>(
  rows: readonly T[],
  columns: readonly Column<T>[],
  sort: Sort | null,
  locale: string,
): T[] {
  const by = sort === null ? undefined : columns.find((column) => column.id === sort.column)?.sort;
  if (sort === null || by === undefined) return [...rows];
  const collator = new Intl.Collator(locale, { numeric: true, sensitivity: 'base' });
  const sign = sort.direction === 'asc' ? 1 : -1;
  return rows
    .map((row, index) => ({ row, index, value: by(row) }))
    .sort((a, b) => {
      if (a.value === null || b.value === null) {
        if (a.value === b.value) return a.index - b.index;
        return a.value === null ? 1 : -1;
      }
      const order =
        typeof a.value === 'number' && typeof b.value === 'number'
          ? a.value - b.value
          : collator.compare(String(a.value), String(b.value));
      return order !== 0 ? sign * order : a.index - b.index;
    })
    .map(({ row }) => row);
}

/** Lower case without accents, for the search. */
function fold(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
}

/** Whether every word of `query` occurs in some column of `row`, ignoring
 * case and accents. */
export function matchesSearch<T>(row: T, columns: readonly Column<T>[], query: string): boolean {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return true;
  const text = fold(columns.map((column) => (column.text ?? column.sort)?.(row) ?? '').join('\n'));
  return words.every((word) => text.includes(word));
}

/** The rows a table shows: those matching `query`, sorted. */
export function tableRows<T>(
  rows: readonly T[],
  columns: readonly Column<T>[],
  sort: Sort | null,
  query: string,
  locale: string,
): T[] {
  return sortRows(
    rows.filter((row) => matchesSearch(row, columns, query)),
    columns,
    sort,
    locale,
  );
}

/** What in a row keeps its own click instead of opening the row. */
const OWN_CLICK = 'a[href], button, input, select, textarea, label, summary';

/** The element a click on a row hit, as `opensRow` needs it. */
interface ClickTarget {
  closest(selectors: string): unknown;
}

/** Whether a click on a row opens it (`DataTable`'s `rowOpen`): the main
 * button with no key held (else it is the browser's, as on a link), not on
 * a link, button or field in the row (`target`: the element clicked; they
 * do their own), and not at the end of selecting text (`selected`: the
 * text selected). */
export function opensRow(
  click: Pick<MouseEvent, 'button' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>,
  target: ClickTarget | null,
  selected: string,
): boolean {
  if (click.button !== 0 || click.ctrlKey || click.metaKey || click.shiftKey || click.altKey) {
    return false;
  }
  if (selected !== '') return false;
  return target?.closest(OWN_CLICK) == null;
}
