// The lists of the blocks built in (the standings, the last and best laps,
// the sector times, the tank and the tires, the series): a line per entry
// below a heading, its columns of fixed widths and the name taking what is
// left. A list is sized to its field in `em` of its text: so many letters
// wide with the name at its least and so many lines high, which the
// component (`BlockList.svelte`) fits into the field. A list may grow with
// its field (`grow`): larger text, and its lines higher than they must be,
// where the field has room below them.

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
 * in `em` of its text, with the name at least `name` wide; a list without
 * lines keeps room for one. */
export function listSize(
  columns: readonly ListColumn[],
  lines: number,
  name = NAME_EM,
): { width: number; height: number } {
  const widths = columns.map((column) => (column === 'name' ? name : column));
  return {
    width:
      widths.reduce((sum, width) => sum + width, 0) +
      Math.max(0, widths.length - 1) * COLUMN_GAP_EM,
    height: (Math.max(1, lines) + 1) * LINE_EM,
  };
}

/** The padding of a block's box (`BlockBox.svelte`) and the largest text
 * of a list, in design pixels; a list that grows with its field may have
 * larger text, and its lines up to `MOST_LINE_EM` high. */
export const BOX_PADDING = 20;
export const MOST_TEXT = 28;
export const MOST_GROWN_TEXT = 40;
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
 * pixels, or `MOST_GROWN_TEXT` for a list that grows with its field. */
export function listText(
  columns: readonly ListColumn[],
  lines: number,
  area: ViewArea,
  unit: number,
  grow = false,
  name = NAME_EM,
): number {
  const room = listRoom(area, unit);
  const size = listSize(columns, lines, name);
  return Math.min(
    room.width / size.width,
    room.height / size.height,
    (grow ? MOST_GROWN_TEXT : MOST_TEXT) * unit,
  );
}
