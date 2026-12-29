// The timing tower's columns: which ones the board has room for, and how
// wide. Each row is a grid of its own, so the widths are worked out here
// rather than left to the grid. All sizes are in pixels of the 1280 × 800
// draft. A few rows grow to fill the board, and what they show grows with
// them as far as the columns have room (`rowSizes`).

import type { MessageKey } from '../i18n';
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
  /** With how many digits metre laps stand behind the laps, such as 3 for
   * "48,007"; 0 without any. */
  metreDigits: number;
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
/** The laps with a metre lap of `digits` digits: up to four digits, the
 * comma and the marks, such as "1234,047", of 12 pixels each, and a
 * gap. */
const metreLapsWidth = (digits: number): [number, number] => [
  16 + 12 * (5 + digits),
  12 * (5 + digits),
];

/** The widths of the columns for `content`. */
function widthsFor(content: TowerContent): typeof WIDTHS {
  return WIDTHS.map(([column, full, min]) =>
    column === 'laps' && content.metreDigits > 0
      ? [column, ...metreLapsWidth(content.metreDigits)]
      : [column, full, min],
  );
}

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

/** How high the window is in pixels of the draft: 800 or more. */
function draftHeight(width: number, height: number): number {
  return Math.max(800, (height * 1280) / Math.max(1, width));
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
  const room = (draftHeight(width, height) - AROUND - (rows - 1) * row.gap) / Math.max(1, rows);
  return Math.min(row.height, room) - row.below >= row.name * TWO_LINES ? 2 : 1;
}

/** The columns shown for `content` in a window `width` wide, what is left
 * of it for the rows, at `scale`, and the least the columns need there. */
function shownColumns(content: TowerContent, width: number, scale: number) {
  const widths = widthsFor(content);
  const mark = content.markByName ? MARK : 0;
  const shown = new Set(
    ORDER.filter((column) => {
      if (column === 'gap' || column === 'interval') return content.race;
      if (column === 'speed' || column === 'fuel') return content[column];
      return true;
    }),
  );
  const room = () => (width - BESIDE) / scale - (shown.size - 1) * GAP;
  const least = () =>
    widths.reduce((sum, [column, , min]) => sum + (shown.has(column) ? min : 0), 0);
  if (room() - least() < NAME_MIN + mark) shown.delete('interval');
  return { widths, mark, shown, room: room(), least: least() };
}

/** The columns shown from left to right with their widths, in a window
 * `width` wide, with what the rows show `scale` times as large. The name
 * gets what the others leave: they narrow first, the tank before all, and
 * if that is not enough the interval goes, which the gaps tell as well. */
export function towerColumns(
  content: TowerContent,
  width: number,
  scale = 1,
): { column: TowerColumn; width: number }[] {
  const { widths: all, mark, shown, room } = shownColumns(content, width, scale);
  const widths = new Map<TowerColumn, number>();
  let name = room;
  for (const [column, full] of all) {
    if (!shown.has(column)) continue;
    widths.set(column, full);
    name -= full;
  }
  for (const [column, full, min] of all) {
    if (!shown.has(column)) continue;
    const give = Math.min(full - min, Math.max(0, NAME_WANTED + mark - name));
    widths.set(column, full - give);
    name += give;
  }
  widths.set('name', name);
  return ORDER.filter((column) => shown.has(column)).map((column) => ({
    column,
    width: (widths.get(column) ?? 0) * scale,
  }));
}

/** How far rows grow at most: further, they would look empty. */
const MOST_GROWN = 1.75;
/** How far the name, the place and the lane grow at most with the rows
 * where the other columns leave the values as they are: the place and the
 * lane still fit their narrowest columns. */
const NAME_GROWN = 1.3;

/** How the rows are sized: `grow` times as high as in the draft, what
 * they show `scale` times as large, and the name, the place and the lane
 * `name` times. */
export interface RowSizes {
  grow: number;
  scale: number;
  name: number;
}

/** The sizes of `rows` rows of the board for `content` in a window `width`
 * by `height`. Up to eight rows grow to fill the board, at most to
 * `MOST_GROWN`; the values grow with them as far as the columns have room,
 * keeping the name its wanted width; the name grows further. */
export function rowSizes(
  content: TowerContent,
  rows: number,
  width: number,
  height: number,
): RowSizes {
  if (rows < 1 || denseRows(rows)) return { grow: 1, scale: 1, name: 1 };
  const room = (draftHeight(width, height) - AROUND - (rows - 1) * ROW.gap) / rows;
  const grow = Math.min(MOST_GROWN, Math.max(1, room / ROW.height));
  const wide = draftWidth(width, height);
  const { shown, mark, least } = shownColumns(content, wide, 1);
  const needs = least + (shown.size - 1) * GAP + NAME_WANTED + mark;
  const scale = Math.min(grow, Math.max(1, (wide - BESIDE) / needs));
  return { grow, scale, name: Math.max(scale, Math.min(grow, NAME_GROWN)) };
}

/** The heading of the column of the tank and the tires: what it shows. */
export function fuelHeading(fuel: boolean, tires: boolean): MessageKey {
  if (fuel && tires) return 'column.fuel_tires';
  return fuel ? 'column.fuel' : 'tires.label';
}
