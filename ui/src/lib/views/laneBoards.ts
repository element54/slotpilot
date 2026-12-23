// The lane boards: a board per lane with a field per value, one row below
// the other. Which rows the boards have follows from what the run uses, the
// same for every lane, so that the rows line up; how the boards share their
// field, and how large, is worked out here from the rows' heights. All
// sizes are in design pixels of a board (`unit` CSS pixels each).

import { isRace, usesFuel, type Snapshot } from '../protocol';
import { penaltyKindsFor } from '../penalties';
import type { ViewRow } from './standings';

/** The rows of a board, from top to bottom. */
export const boardRowNames = [
  'title',
  'position',
  'time',
  'now',
  'ghost',
  'laps',
  'gap',
  'best',
  'recent',
  'fuel',
  'tires',
  'penalty',
  'pits',
  'change',
  'driver',
  'car',
] as const;
export type BoardRow = (typeof boardRowNames)[number];

/** The height of each row; `best` with the line of its captions. */
const HEIGHTS: Record<BoardRow, number> = {
  title: 50,
  position: 88,
  time: 122,
  now: 36,
  ghost: 54,
  laps: 80,
  gap: 72,
  best: 66,
  recent: 46,
  fuel: 40,
  tires: 40,
  penalty: 42,
  pits: 38,
  change: 42,
  driver: 44,
  car: 40,
};
/** On a narrow board the laps have no gap beside them, and what the ghost
 * drives stands on a line of its own. */
const NARROW_HEIGHTS: Partial<Record<BoardRow, number>> = { laps: 62, ghost: 70 };

/** Between the rows, and above and below them on the board. */
export const BOARD_GAP = 8;
export const BOARD_PADDING = 24;

/** The least width of a board: with every value, and narrow, with those
 * left out that many lanes have no room for. */
const WIDTH = 410;
const NARROW_WIDTH = 285;
/** Between the two halves of a split board. */
const SPLIT_GAP = 16;

/** From this many lanes on the boards are narrow: no car's image, no speed
 * of the best lap, the tires by their symbol, a recent lap less, and the
 * gap and the pit stops each in a row of their own. */
export const NARROW_LANES = 6;

/** The recent laps a board shows beside the last lap. */
export const recentCount = (narrow: boolean): number => (narrow ? 3 : 4);

/** What the boards have to show, the same for all of them. */
export interface BoardContent {
  /** The gap (or the spread): races only. */
  gap: boolean;
  ghost: boolean;
  fuel: boolean;
  tires: boolean;
  /** The penalties, wherever race control may give one. */
  penalty: boolean;
  /** The pit stops, beside the penalties or in a row of their own. */
  pits: boolean;
  /** The next driver change of a team. */
  change: boolean;
}

/** What the boards of `rows` (the lanes shown) have to show in `snapshot`:
 * a value the run uses has its row on every board, also while only one lane
 * has something in it. */
export function boardContent(
  snapshot: Pick<Snapshot, 'kind'>,
  rows: readonly ViewRow[],
  ghost: boolean,
): BoardContent {
  const race = isRace(snapshot.kind);
  const fuel = usesFuel(snapshot.kind) && rows.some((row) => row.fuel !== null);
  const tires = usesFuel(snapshot.kind) && rows.some((row) => row.tires !== null);
  const penalty = penaltyKindsFor(snapshot.kind).length > 0;
  return {
    gap: race,
    ghost,
    fuel,
    tires,
    penalty,
    pits:
      penalty &&
      (fuel || tires || rows.some((row) => row.pit_stops > 0 || row.pit_stops_open !== null)),
    change: rows.some((row) => row.next_change !== null),
  };
}

/** The rows of every board for `content`, from top to bottom. */
export function boardRows(content: BoardContent, narrow: boolean): BoardRow[] {
  const optional: Partial<Record<BoardRow, boolean>> = {
    ghost: content.ghost,
    gap: content.gap && narrow,
    fuel: content.fuel,
    tires: content.tires,
    penalty: content.penalty,
    pits: content.pits && narrow,
    change: content.change,
  };
  return boardRowNames.filter((row) => optional[row] ?? true);
}

/** The height of `row` on a board. */
export function rowHeight(row: BoardRow, narrow: boolean): number {
  return (narrow ? NARROW_HEIGHTS[row] : undefined) ?? HEIGHTS[row];
}

/** The size of the upright caption `text` beside `row`, as a share of the
 * usual one: smaller where it would run into the captions next to it. */
export function captionShare(row: BoardRow, text: string, narrow: boolean): number {
  const LETTER = 8.2;
  return Math.min(1, (rowHeight(row, narrow) + BOARD_GAP / 2) / (LETTER * [...text].length));
}

/** The rows of a split board: on the left what changes with each lap, on
 * the right the rest. */
export function splitRows(rows: readonly BoardRow[]): [BoardRow[], BoardRow[]] {
  const at = rows.indexOf('best');
  return [rows.slice(0, at), rows.slice(at)];
}

const stackHeight = (rows: readonly BoardRow[], narrow: boolean): number =>
  rows.reduce((sum, row) => sum + rowHeight(row, narrow), 0) +
  BOARD_GAP * Math.max(0, rows.length - 1);

/** How the boards share their field. */
export interface BoardGrid {
  columns: number;
  rows: number;
  narrow: boolean;
  /** The rows of a board in two halves side by side: for a board much
   * wider than high, as of a single lane on a wide screen. */
  split: boolean;
  /** CSS pixels per design pixel. */
  unit: number;
}

/** How much larger a grid of more lines must draw the boards to be taken
 * instead, and one of split boards, which are read less easily. */
const WORTH = 1.05;
const WORTH_SPLIT = 1.2;

/** How the boards of `lanes` lanes share a field of `width` × `height` CSS
 * pixels with `gap` between them (a 16:9 screen before it is measured): of
 * the grids without a whole column empty the one that draws them largest,
 * the boards whole or split. */
export function boardGrid(
  lanes: number,
  width: number,
  height: number,
  gap: number,
  content: BoardContent,
): BoardGrid {
  if (width <= 0 || height <= 0) return boardGrid(lanes, 1884, 840, 18, content);
  const count = Math.max(1, lanes);
  const narrow = count >= NARROW_LANES;
  const rows = boardRows(content, narrow);
  const boardWidth = narrow ? NARROW_WIDTH : WIDTH;
  const [left, right] = splitRows(rows);
  const whole = { width: boardWidth, height: stackHeight(rows, narrow) + BOARD_PADDING };
  const halves = {
    width: 2 * boardWidth + SPLIT_GAP,
    height: Math.max(stackHeight(left, narrow), stackHeight(right, narrow)) + BOARD_PADDING,
  };
  let best: BoardGrid | null = null;
  // The widest grid first: lanes side by side are compared at a glance.
  for (let columns = count; columns >= 1; columns--) {
    const lines = Math.ceil(count / columns);
    if ((columns - 1) * lines >= count) continue;
    const cellWidth = (width - gap * (columns - 1)) / columns;
    const cellHeight = (height - gap * (lines - 1)) / lines;
    for (const split of [false, true]) {
      const draft = split ? halves : whole;
      const unit = Math.min(cellWidth / draft.width, cellHeight / draft.height);
      if (best === null || unit > best.unit * (split && !best.split ? WORTH_SPLIT : WORTH)) {
        best = { columns, rows: lines, narrow, split, unit: Math.max(0, unit) };
      }
    }
  }
  return best!;
}

/** The share of its size a text of `text` is set in to fit where `chars`
 * characters fit at the full size: a time of over a minute gets smaller,
 * never cut. */
export function textShare(text: string, chars: number): number {
  return Math.min(1, chars / Math.max(1, [...text].length));
}
