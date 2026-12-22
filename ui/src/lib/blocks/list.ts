// The lists of the blocks built in (the standings, the last and best laps,
// the sector times, the tank and the tires, the series): a line per entry
// below a heading, its columns of fixed widths and the name taking what is
// left. A list is sized to its field in `em` of its text: so many letters
// wide with the name at its least and so many lines high, which the
// component (`BlockList.svelte`) fits into the field. Every list grows with
// its field: larger text, and its lines higher than they must be, where
// the field has room below them. A line may have two rows, the name above
// the numbers (in a tall, narrow field, `fittingRows`), and a list may leave
// out the columns that give way first, for larger text (`fittingChoice`).

import type { ViewArea } from '../views/viewApi';

/** A column of a list: its width in `em`, or `name`, the column that takes
 * what is left, at least `NAME_EM`. */
export type ListColumn = number | 'name';

/** The least width of the name, between the columns and the height of a
 * line, in `em` of the list's text. */
export const NAME_EM = 7;
export const COLUMN_GAP_EM = 0.6;
export const LINE_EM = 1.7;

/** The widths of the columns most lists have, in `em`: the place, the
 * lane's colour, a lap time and a count of laps. */
export const PLACE_EM = 2;
export const LANE_EM = 0.35;
export const TIME_EM = 4.6;
export const LAPS_EM = 2.8;

/** The CSS columns of a line of a list with `columns`. */
export function listTemplate(columns: readonly ListColumn[]): string {
  return columns.map((column) => (column === 'name' ? 'minmax(0, 1fr)' : `${column}em`)).join(' ');
}

/** How large a list with `columns` and `lines` lines below its heading is,
 * in `em` of its text, with the name at least `name` wide and `rows` rows a
 * line; a list without lines keeps room for one. */
export function listSize(
  columns: readonly ListColumn[],
  lines: number,
  name = NAME_EM,
  rows = 1,
): { width: number; height: number } {
  const widths = columns.map((column) => (column === 'name' ? name : column));
  return {
    width:
      widths.reduce((sum, width) => sum + width, 0) +
      Math.max(0, widths.length - 1) * COLUMN_GAP_EM,
    height: (rows * Math.max(1, lines) + 1) * LINE_EM,
  };
}

/** The least width of the name in a line of two rows, in `em`: the name
 * spans the columns after it, which stand below it, so it needs only what
 * they leave of `name`. */
export function spanningName(columns: readonly ListColumn[], name = NAME_EM): number {
  const below = columns.slice(columns.indexOf('name') + 1) as number[];
  const width = below.reduce((sum, column) => sum + column + COLUMN_GAP_EM, 0);
  return Math.max(0, name - width);
}

/** The padding of a block's box (`BlockBox.svelte`) and the largest text
 * of a list, in design pixels, and the most its lines grow, in `em`. */
export const BOX_PADDING = 20;
export const MOST_TEXT = 40;
export const MOST_LINE_EM = 2.6;

/** The room a list has in a block's field of `area` (CSS pixels) with
 * `unit` CSS pixels a design pixel: the field without the box's
 * padding. */
export function listRoom(area: ViewArea, unit: number): ViewArea {
  return {
    width: Math.max(0, area.width - 2 * BOX_PADDING * unit),
    height: Math.max(0, area.height - 2 * BOX_PADDING * unit),
  };
}

/** How large the text of a list with `columns` and `lines` lines is in a
 * field of `area` with `unit`, in CSS pixels, as `BlockList.svelte` sets
 * it: as large as lets the list fit its room, at most `MOST_TEXT` design
 * pixels; the name at least `name` wide, `rows` rows a line. */
export function listText(
  columns: readonly ListColumn[],
  lines: number,
  area: ViewArea,
  unit: number,
  { name = NAME_EM, rows = 1 }: { name?: number; rows?: number } = {},
): number {
  const room = listRoom(area, unit);
  const size = listSize(columns, lines, name, rows);
  return Math.min(room.width / size.width, room.height / size.height, MOST_TEXT * unit);
}

/** Text this large, in design pixels, is large enough with every column;
 * smaller, a column stays only while the text stays at least this share of
 * what it is with all that give way left out. */
export const ENOUGH_TEXT = 24;
export const KEEP_SHARE = 0.85;

/** Which of `choices` a list shows, ordered from every column to the
 * fewest, those that give way first left out first; `text` gives the size
 * of the text of each in CSS pixels, with `unit` CSS pixels a design
 * pixel. The first where the text is large enough, else as few left out as
 * keep the text nearly as large as it gets. */
export function fittingChoice<T>(
  choices: readonly T[],
  text: (choice: T) => number,
  unit: number,
): T {
  const fewest = choices[choices.length - 1];
  const wanted = Math.min(ENOUGH_TEXT * unit, KEEP_SHARE * text(fewest));
  return choices.find((choice) => text(choice) >= wanted) ?? fewest;
}

/** Two rows a line only where their text is at least this much larger
 * than one row's. */
export const CLEARLY_LARGER = 1.25;

/** One row a line, or two, the name above the numbers, where one row's
 * text is smaller than `ENOUGH_TEXT` design pixels and two make it clearly
 * larger (a tall, narrow field, few lines); `form` gives what a list of so
 * many rows a line shows and the size of its text in CSS pixels, with
 * `unit` CSS pixels a design pixel. */
export function fittingRows<T>(
  form: (rows: number) => { choice: T; text: number },
  unit: number,
): { choice: T; rows: number } {
  const one = form(1);
  if (one.text >= ENOUGH_TEXT * unit) return { choice: one.choice, rows: 1 };
  const two = form(2);
  return two.text > 0 && two.text >= CLEARLY_LARGER * one.text
    ? { choice: two.choice, rows: 2 }
    : { choice: one.choice, rows: 1 };
}
