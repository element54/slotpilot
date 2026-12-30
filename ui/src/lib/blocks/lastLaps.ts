// The block `last-laps`: the latest laps of each lane the display shows,
// in the order of the race, newest first, as many as the snapshot carries
// (`Standing.recent_laps_ms`), marked as the driver cockpit marks them
// (`recentLaps`, lib/views/cockpit.ts): the fastest lap of all lanes, the
// driver's own best and a lap far slower than it. A narrow field shows
// fewer laps rather than tiny ones (`fittingLaps`), and a tall, narrow one
// puts them below the name (`fittingLapRows`).

import type { FormDescription, FormValues } from '../form/described';
import type { Snapshot } from '../protocol';
import type { ViewArea } from '../views/viewApi';
import { recentLaps, type CockpitLap } from '../views/cockpit';
import { fastestTime, viewRows } from '../views/standings';
import { fittingRows, LANE_EM, listText, spanningName, TIME_EM, type ListColumn } from './list';
import { isOn, switchSetting } from './settings';

/** Its own settings: the marks of the laps. */
export const lastLapsSettings: FormDescription = [switchSetting('marks', 'blocks.last_laps.marks')];

/** A line of the list: a lane and its latest laps, newest first. */
export interface LastLapsRow {
  lane: number;
  laps: CockpitLap[];
}

/** The lines of the lanes shown, in the order of the race, and how many
 * laps the longest has (at least one, for the list's width). */
export function lastLapRows(
  snapshot: Pick<Snapshot, 'standings' | 'kind' | 'qualifying'>,
  lanes: number[],
  options: Readonly<FormValues>,
): { rows: LastLapsRow[]; columns: number } {
  const fastest = fastestTime(snapshot.standings, snapshot.qualifying?.plan);
  const marks = isOn(options, 'marks');
  const rows = viewRows(snapshot.standings, lanes, snapshot.kind, snapshot.qualifying?.plan).map(
    ({ lane }) => {
      const standing = snapshot.standings.find((each) => each.lane === lane)!;
      const laps = recentLaps(standing, fastest)
        .reverse()
        // A time that does not count says so in any case.
        .map((lap) => (marks || lap.mark === 'off-pace' ? lap : { ...lap, mark: null }));
      return { lane, laps };
    },
  );
  return { rows, columns: Math.max(1, ...rows.map((row) => row.laps.length)) };
}

/** The columns of the list with `laps` laps: the lane's colour, the name
 * and a lap time each. */
export function lastLapsColumns(laps: number): ListColumn[] {
  return [LANE_EM, 'name', ...Array.from({ length: laps }, () => TIME_EM)];
}

/** How many of `available` laps a list of `lines` lines with `rows` rows
 * a line shows in a field of `area` (CSS pixels) with `unit` CSS pixels a
 * design pixel: as many as keep its text at least 60 % as large as with
 * one lap, at least one. */
export function fittingLaps(
  available: number,
  lines: number,
  area: ViewArea,
  unit: number,
  rows = 1,
): number {
  const text = (laps: number) => lastLapsText(laps, lines, area, unit, rows);
  const least = text(1) * 0.6;
  let laps = 1;
  while (laps < available && text(laps + 1) >= least) laps += 1;
  return laps;
}

/** How large the text of a list of `laps` laps is, in CSS pixels; in two
 * rows the name spans the laps below it. */
function lastLapsText(laps: number, lines: number, area: ViewArea, unit: number, rows: number) {
  const columns = lastLapsColumns(laps);
  return listText(columns, lines, area, unit, {
    name: rows === 1 ? undefined : spanningName(columns),
    rows,
  });
}

/** How many laps the list shows (`fittingLaps`), in one row a line or in
 * two, the laps below the name, where that makes the text clearly larger
 * (`fittingRows`). */
export function fittingLapRows(
  available: number,
  lines: number,
  area: ViewArea,
  unit: number,
): { laps: number; rows: number } {
  const { choice: laps, rows } = fittingRows((rows) => {
    const laps = fittingLaps(available, lines, area, unit, rows);
    return { choice: laps, text: lastLapsText(laps, lines, area, unit, rows) };
  }, unit);
  return { laps, rows };
}
