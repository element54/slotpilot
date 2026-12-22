// The block `best-laps`: the best lap of each lane the display shows,
// fastest first, with its place among every lane of the run and its gap to
// the fastest lap. Lanes without a lap time come last, in the order of the
// race. A narrow field leaves out the gap, for larger text (`fittingGap`),
// and a tall, narrow one puts the times below the name
// (`fittingBestLaps`).

import type { FormDescription } from '../form/described';
import type { Standing } from '../protocol';
import type { ViewArea } from '../views/viewApi';
import {
  fittingChoice,
  fittingRows,
  LANE_EM,
  listText,
  PLACE_EM,
  spanningName,
  TIME_EM,
  type ListColumn,
} from './list';
import { switchSetting } from './settings';

/** Its own settings: the gap to the fastest lap. */
export const bestLapsSettings: FormDescription = [switchSetting('gap', 'blocks.best_laps.gap')];

/** A line of the list. */
export interface BestLapRow {
  lane: number;
  /** Among every lane, counted from 1, equal for equal times; `null`
   * without a lap time. */
  place: number | null;
  ms: number | null;
  /** To the fastest lap of every lane; `null` for it and without a time. */
  gap: number | null;
  /** The fastest lap of every lane. */
  fastest: boolean;
}

/** The lines of `lanes`, fastest first. */
export function bestLapRows(
  standings: readonly Standing[],
  lanes: readonly number[],
): BestLapRow[] {
  const times = standings
    .map((standing) => standing.best_lap_ms)
    .filter((ms): ms is number => ms !== null)
    .sort((a, b) => a - b);
  const fastest = times[0] ?? null;
  const rows = standings
    .filter((standing) => lanes.includes(standing.lane))
    .map(({ lane, best_lap_ms: ms }): BestLapRow => ({
      lane,
      place: ms === null ? null : times.indexOf(ms) + 1,
      ms,
      gap: ms === null || fastest === null || ms === fastest ? null : ms - fastest,
      fastest: ms !== null && ms === fastest,
    }));
  // Stable: equal times and lanes without one keep the order of the race.
  return rows.sort((a, b) => (a.ms ?? Infinity) - (b.ms ?? Infinity));
}

/** The columns of the list (`list.ts`): the place, the lane's colour, the
 * name, the best lap and, with `gap`, the gap. */
export function bestLapsColumns(gap: boolean): ListColumn[] {
  return [PLACE_EM, LANE_EM, 'name', TIME_EM, ...(gap ? [TIME_EM] : [])];
}

/** How large the text of the list is, in CSS pixels; in two rows the name
 * spans the times below it. */
function bestLapsText(gap: boolean, lines: number, area: ViewArea, unit: number, rows: number) {
  const columns = bestLapsColumns(gap);
  return listText(columns, lines, area, unit, {
    name: rows === 1 ? undefined : spanningName(columns),
    rows,
  });
}

/** Whether a list of `lines` lines with `rows` rows a line shows the gap
 * switched on (`gap`) in a field of `area` (CSS pixels) with `unit` CSS
 * pixels a design pixel: not where it keeps the text much smaller
 * (`fittingChoice`). */
export function fittingGap(
  gap: boolean,
  lines: number,
  area: ViewArea,
  unit: number,
  rows = 1,
): boolean {
  if (!gap) return false;
  return fittingChoice(
    [true, false],
    (shown) => bestLapsText(shown, lines, area, unit, rows),
    unit,
  );
}

/** Whether the list shows the gap (`fittingGap`), in one row a line or in
 * two, the times below the name, where that makes the text clearly larger
 * (`fittingRows`). */
export function fittingBestLaps(
  gap: boolean,
  lines: number,
  area: ViewArea,
  unit: number,
): { gap: boolean; rows: number } {
  const { choice, rows } = fittingRows((rows) => {
    const shown = fittingGap(gap, lines, area, unit, rows);
    return { choice: shown, text: bestLapsText(shown, lines, area, unit, rows) };
  }, unit);
  return { gap: choice, rows };
}
