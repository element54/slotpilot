import type { Lane } from '../protocol';

/** How many lane cards the big-screen view puts side by side: one row for
 * up to three lanes, two rows as even as possible up to eight, else three
 * rows, so that the cards keep about the shape they have with eight. */
export function gridColumns(lanes: number): number {
  if (lanes <= 3) return Math.max(1, lanes);
  if (lanes <= 8) return Math.ceil(lanes / 2);
  return Math.ceil(lanes / 3);
}

/** A board of panels one under another in columns (the vintage board):
 * one column up to four lanes, two up to eight, else three, so that a
 * column holds at most six panels. */
export function panelColumns(lanes: number): number {
  if (lanes <= 4) return 1;
  if (lanes <= 8) return 2;
  return 3;
}

/** How many columns the cockpit in columns puts side by side: one per
 * lane up to eight lanes, else two rows of them. */
export function laneColumns(lanes: number): number {
  if (lanes <= 8) return Math.max(1, lanes);
  return Math.ceil(lanes / 2);
}

/** Whether a list of one row per lane (the timing tower) needs its dense
 * rows to fit: more than eight lanes. */
export function denseRows(lanes: number): boolean {
  return lanes > 8;
}

/** Whether one of the lanes in `shown` has its driver's photo and its
 * car's image, side by side: cards no wider than high then give them a
 * line of their own. */
export function hasBothPictures(
  lanes: readonly Pick<Lane, 'driver' | 'car'>[],
  shown: readonly number[],
): boolean {
  return shown.some((lane) => Boolean(lanes[lane]?.driver?.photo && lanes[lane]?.car?.photo));
}
