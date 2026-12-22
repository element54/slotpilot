// The block `fuel`: the tank of each lane the display shows, in the order
// of the race, as the lane cards and the cockpits show it (FuelBar.svelte),
// with what the cockpit says below it (`fuelHint`: the laps left, where to
// refuel when low or empty) and the pit stops made and still required
// (`pitBadge`, lib/pits.ts). A narrow field leaves out the pit stops, for a
// larger tank (`fittingPits`), and a tall, narrow one puts the tank below
// the name (`fittingFuel`).

import type { FormDescription, FormValues } from '../form/described';
import type { MessageKey } from '../i18n';
import type { Fuel, Snapshot } from '../protocol';
import { fuelHint } from '../views/cockpit';
import { viewRows } from '../views/standings';
import type { ViewArea } from '../views/viewApi';
import {
  fittingChoice,
  fittingRows,
  LANE_EM,
  listText,
  spanningName,
  type ListColumn,
} from './list';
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

/** The columns of the list (`list.ts`): the lane's colour, the name, the
 * tank and, with `pits`, the pit stops. */
export function fuelColumns(pits: boolean): ListColumn[] {
  return [LANE_EM, 'name', 12, ...(pits ? [9] : [])];
}

/** How large the text of a list of `entries` lanes with `hints` lines of
 * hints is, in CSS pixels, with `rows` rows a lane; in two rows the name
 * spans the tank and the pit stops below it. */
function fuelText(
  pits: boolean,
  entries: number,
  hints: number,
  area: ViewArea,
  unit: number,
  rows: number,
): number {
  const columns = fuelColumns(pits);
  return listText(columns, entries * rows + hints, area, unit, {
    name: rows === 1 ? undefined : spanningName(columns),
  });
}

/** Whether a list of `entries` lanes, `hints` lines of hints and `rows`
 * rows a lane shows the pit stops switched on (`pits`) in a field of
 * `area` (CSS pixels) with `unit` CSS pixels a design pixel: not where
 * they keep the text much smaller (`fittingChoice`). */
export function fittingPits(
  pits: boolean,
  entries: number,
  hints: number,
  area: ViewArea,
  unit: number,
  rows = 1,
): boolean {
  if (!pits) return false;
  return fittingChoice(
    [true, false],
    (shown) => fuelText(shown, entries, hints, area, unit, rows),
    unit,
  );
}

/** Whether the list shows the pit stops (`fittingPits`), in one row a lane
 * or in two, the tank below the name, where that makes the text clearly
 * larger (`fittingRows`). */
export function fittingFuel(
  pits: boolean,
  entries: number,
  hints: number,
  area: ViewArea,
  unit: number,
): { pits: boolean; rows: number } {
  const { choice, rows } = fittingRows((rows) => {
    const shown = fittingPits(pits, entries, hints, area, unit, rows);
    return { choice: shown, text: fuelText(shown, entries, hints, area, unit, rows) };
  }, unit);
  return { pits: choice, rows };
}
