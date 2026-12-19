// The block `fuel`: the tank of each lane the display shows, in the order
// of the race, as the lane cards and the cockpits show it (FuelBar.svelte),
// with what the cockpit says below it (`fuelHint`: the laps left, where to
// refuel when low or empty) and the pit stops made and still required
// (`pitBadge`, lib/pits.ts).

import type { FormDescription, FormValues } from '../form/described';
import type { MessageKey } from '../i18n';
import type { Fuel, Snapshot } from '../protocol';
import { fuelHint } from '../views/cockpit';
import { viewRows } from '../views/standings';
import { isOn, switchSetting } from './settings';

/** Its own settings: the cockpit's hint, and the pit stops. */
export const fuelSettings: FormDescription = [
  switchSetting('hint', 'blocks.fuel.hint'),
  switchSetting('pits', 'blocks.fuel.pits'),
];

/** A line of the list. */
export interface FuelRow {
  lane: number;
  fuel: Fuel | null;
  /** The cockpit's hint, if switched on. */
  hint: { key: MessageKey; params: { count?: number } } | null;
  /** The pit stops, if switched on: made, and still required (`null`
   * without such a rule). */
  pits: { made: number; open: number | null } | null;
}

/** The lines of the lanes shown, in the order of the race; none when the
 * run has no fuel. */
export function fuelRows(
  snapshot: Pick<Snapshot, 'standings' | 'kind' | 'track'>,
  lanes: number[],
  options: Readonly<FormValues>,
): FuelRow[] {
  const rows = viewRows(snapshot.standings, lanes, snapshot.kind);
  if (!rows.some((row) => row.fuel !== null)) return [];
  return rows.map((row) => ({
    lane: row.lane,
    fuel: row.fuel,
    hint:
      row.fuel && isOn(options, 'hint')
        ? fuelHint(row.fuel, snapshot.track.lanes[row.lane]?.refuel)
        : null,
    pits: isOn(options, 'pits') ? { made: row.pit_stops, open: row.pit_stops_open } : null,
  }));
}
