// How large the numbers of the result screens (winner screen, finish screen
// of a heat) are written. Their columns are as wide as their longest value;
// where that would leave the names too little room, as with a metre lap's
// "+12 Teilstriche", all numbers of a list shrink alike. All lengths are in
// pixels of the draft.

/** The advance of a character of the numbers' font, as a share of its size. */
const ADVANCE = 0.6;
/** Smaller than this share the numbers never get. */
const LEAST = 0.5;

export interface NumberColumn {
  texts: readonly string[];
  /** The width the column has at least, at the full size; it shrinks with
   * the numbers. */
  least: number;
}

/** How wide `text` is in the numbers' font at `size`. */
export function numberWidth(text: string, size: number): number {
  return text.length * ADVANCE * size;
}

/** The share of `size` at which `columns` take no more than `room`. */
export function numbersShare(columns: readonly NumberColumn[], size: number, room: number): number {
  const width = (share: number) =>
    columns.reduce(
      (sum, { texts, least }) =>
        sum + share * Math.max(least, ...texts.map((text) => numberWidth(text, size))),
      0,
    );
  for (let percent = 100; percent > 100 * LEAST; percent--) {
    if (width(percent / 100) <= room) return percent / 100;
  }
  return LEAST;
}
