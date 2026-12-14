// The timing tower's columns: which ones the board has room for, and how
// wide. Each row is a grid of its own, so the widths are worked out here
// rather than left to the grid. All sizes are in pixels of the 1280 × 800
// draft.

import { denseRows } from './layout';
import { LAST_SHARE } from './names';

export type TowerColumn =
  'position' | 'lane' | 'name' | 'laps' | 'last' | 'best' | 'speed' | 'gap' | 'interval' | 'fuel';

/** What the board has to show. */
export interface TowerContent {
  /** Gap and interval. */
  race: boolean;
  speed: boolean;
  fuel: boolean;
  /** The finish mark stands beside the names. */
  markByName: boolean;
}

/** Beside the rows: the view's padding, the column on the right with its
 * gap, and the padding of the rows. */
const BESIDE = 2 * 28 + 300 + 24 + 2 * 16;
const GAP = 8;
/** What the name gets before the other columns may be wider than they
 * must be, and what it gets at least. */
const NAME_WANTED = 200;
const NAME_MIN = 160;
/** A finish mark beside the name, with its gap. */
const MARK = 110;

/** The other columns in the order in which they give way to the name, with
 * their width where there is room and the least their values need. */
const WIDTHS: [Exclude<TowerColumn, 'name'>, number, number][] = [
  ['fuel', 200, 128],
  ['interval', 136, 120],
  ['position', 56, 48],
  ['lane', 64, 48],
  ['laps', 72, 52],
  ['speed', 80, 54],
  ['best', 120, 96],
  ['last', 120, 96],
  ['gap', 136, 120],
];

const ORDER: TowerColumn[] = [
  'position',
  'lane',
  'name',
  'laps',
  'last',
  'best',
  'speed',
  'gap',
  'interval',
  'fuel',
];

/** How wide the window is in pixels of the draft, which is scaled to fit
 * it: 1280 or more. */
export function draftWidth(width: number, height: number): number {
  return Math.max(1280, (width * 800) / Math.max(1, height));
}

/** The rows: how high they are with room for that, the gap between them,
 * what their bottom edge keeps free, and the size of the names. */
const ROW = { height: 84, gap: 12, below: 10, name: 20 };
const DENSE_ROW = { height: 40, gap: 4, below: 0, name: 15 };
/** Above and below the rows: the view's padding, the headings, the legend
 * and the gaps between them. */
const AROUND = 170;
/** How high a first and a last name below each other are, as a share of
 * the first name's size. */
const TWO_LINES = 1.15 * (1 + LAST_SHARE);

/** How many lines a driver's name has room for, in a window `width` by
 * `height` with `rows` rows. */
export function nameLines(rows: number, width: number, height: number): number {
  const row = denseRows(rows) ? DENSE_ROW : ROW;
  const draftHeight = Math.max(800, (height * 1280) / Math.max(1, width));
  const room = (draftHeight - AROUND - (rows - 1) * row.gap) / Math.max(1, rows);
  return Math.min(row.height, room) - row.below >= row.name * TWO_LINES ? 2 : 1;
}

/** The columns shown from left to right with their widths, in a window
 * `width` wide. The name gets what the others leave: they narrow first,
 * the tank before all, and if that is not enough the interval goes, which
 * the gaps tell as well. */
export function towerColumns(
  content: TowerContent,
  width: number,
): { column: TowerColumn; width: number }[] {
  const mark = content.markByName ? MARK : 0;
  const shown = new Set(
    ORDER.filter((column) => {
      if (column === 'gap' || column === 'interval') return content.race;
      if (column === 'speed' || column === 'fuel') return content[column];
      return true;
    }),
  );
  const room = () => width - BESIDE - (shown.size - 1) * GAP;
  const least = () =>
    WIDTHS.reduce((sum, [column, , min]) => sum + (shown.has(column) ? min : 0), 0);
  if (room() - least() < NAME_MIN + mark) shown.delete('interval');

  const widths = new Map<TowerColumn, number>();
  let name = room();
  for (const [column, full] of WIDTHS) {
    if (!shown.has(column)) continue;
    widths.set(column, full);
    name -= full;
  }
  for (const [column, full, min] of WIDTHS) {
    if (!shown.has(column)) continue;
    const give = Math.min(full - min, Math.max(0, NAME_WANTED + mark - name));
    widths.set(column, full - give);
    name += give;
  }
  widths.set('name', name);
  return ORDER.filter((column) => shown.has(column)).map((column) => ({
    column,
    width: widths.get(column) ?? 0,
  }));
}
