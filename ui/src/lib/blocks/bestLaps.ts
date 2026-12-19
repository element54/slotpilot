// The block `best-laps`: the best lap of each lane the display shows,
// fastest first, with its place among every lane of the run and its gap to
// the fastest lap. Lanes without a lap time come last, in the order of the
// race.

import type { FormDescription } from '../form/described';
import type { Standing } from '../protocol';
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
