// The block `tires`: the tires of each lane the display shows, in the
// order of the race, as the lane cards show them (TireBar.svelte), and
// above them, if wished, the weather as the TV's head shows it
// (WeatherBanner.svelte): the rain, and a change coming.

import type { FormDescription } from '../form/described';
import type { Snapshot, Tires } from '../protocol';
import { viewRows } from '../views/standings';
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
