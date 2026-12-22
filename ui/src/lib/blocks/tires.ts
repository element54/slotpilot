// The block `tires`: the tires of each lane the display shows, in the
// order of the race, as the lane cards show them (TireBar.svelte), and
// above them, if wished, the weather as the TV's head shows it
// (WeatherBanner.svelte): the rain, and a change coming. A tall, narrow
// field puts the tires below the name (`fittingTireRows`).

import type { FormDescription } from '../form/described';
import type { Snapshot, Tires } from '../protocol';
import { viewRows } from '../views/standings';
import type { ViewArea } from '../views/viewApi';
import { fittingRows, LANE_EM, listText, spanningName, type ListColumn } from './list';
import { switchSetting } from './settings';

/** Its own settings: the weather. */
export const tiresSettings: FormDescription = [switchSetting('weather', 'blocks.tires.weather')];

/** The tires of the lanes shown, in the order of the race; none when the
 * run has no tire wear. */
export function tireRows(
  snapshot: Pick<Snapshot, 'standings' | 'kind'>,
  lanes: number[],
): { lane: number; tires: Tires | null }[] {
  const rows = viewRows(snapshot.standings, lanes, snapshot.kind);
  if (!rows.some((row) => row.tires !== null)) return [];
  return rows.map((row) => ({ lane: row.lane, tires: row.tires }));
}

/** The columns of the list (`list.ts`): the lane's colour, the name and
 * the tires. */
export const tireColumns: ListColumn[] = [LANE_EM, 'name', 13];

/** How many rows a lane of a list of `entries` lanes has, with the
 * weather's line if `weather`, in a field of `area` (CSS pixels) with
 * `unit` CSS pixels a design pixel: two, the tires below the name, where
 * that makes the text clearly larger (`fittingRows`). */
export function fittingTireRows(
  entries: number,
  weather: boolean,
  area: ViewArea,
  unit: number,
): number {
  return fittingRows(
    (rows) => ({
      choice: rows,
      text: listText(tireColumns, entries * rows + (weather ? 1 : 0), area, unit, {
        name: rows === 1 ? undefined : spanningName(tireColumns),
      }),
    }),
    unit,
  ).rows;
}
