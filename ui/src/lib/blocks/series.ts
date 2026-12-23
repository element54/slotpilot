// The block `series`: the table of the race series the race counts for
// (`Snapshot.series_choice`), read from the service without a login
// (`GET /api/series/{id}`, as the series page reads it): the place, the
// competitor and the points, the best first, at most `SERIES_ROWS` lines,
// the drivers of the lanes the display chose (in a series of teams their
// saved teams) among them as on the winner screen (`winnerRows`). It reads the table again whenever the series, its
// round or the race's state changes, so a result just saved shows.

import { shownName } from '../driverNames';
import type { SeriesDetail } from '../api';
import type { FormDescription } from '../form/described';
import type { Translate } from '../i18n';
import type { Lane, Snapshot } from '../protocol';
import { roundLabel, winnerRows } from '../series';
import { ownCompetitors } from '../views/podium';
import { switchSetting } from './settings';

/** Its own settings: the series' name and round above the table. */
export const seriesSettings: FormDescription = [
  switchSetting('title', 'blocks.series.title_setting'),
];

/** The most lines the table shows. */
export const SERIES_ROWS = 10;

/** The series to read and when to read it again: its id and a key that
 * changes with the series, its round and the race's state; `null`
 * without a series. */
export function seriesWanted(
  snapshot: Pick<Snapshot, 'series_choice' | 'state'>,
): { id: number; key: string } | null {
  const choice = snapshot.series_choice ?? null;
  if (choice === null) return null;
  return { id: choice.series, key: `${choice.series}:${choice.round ?? ''}:${snapshot.state}` };
}

/** A line of the table. */
export interface SeriesLine {
  id: number;
  place: number;
  name: string;
  total: number;
  /** A competitor on a lane the display chose. */
  own: boolean;
}

/** The lines of `detail`'s table, with the competitors on `lanes` (all
 * lanes of the track: none stands out) kept among them. */
export function seriesLines(
  detail: SeriesDetail,
  lanes: readonly number[],
  trackLanes: readonly Lane[],
): SeriesLine[] {
  const chosen = lanes.length >= trackLanes.length ? null : lanes;
  const own = ownCompetitors(chosen, trackLanes, detail.series.kind);
  const rows = detail.table.rows.map((row) => ({
    id: row.competitor.id,
    place: row.place,
    name: shownName(row.competitor),
    total: row.total,
    own: own.includes(row.competitor.id),
  }));
  return winnerRows(rows, SERIES_ROWS, own);
}

/** The series' name and the round the race counts for, e.g. "Club cup ·
 * Round 3"; the name alone without the round. */
export function seriesTitle(detail: SeriesDetail, round: number | null, t: Translate): string {
  const rounds = detail.series.rounds;
  const index = rounds.findIndex((each) => each.id === round);
  if (index < 0) return detail.series.name;
  return t('series.round_in', {
    series: detail.series.name,
    round: roundLabel(rounds[index], index, t),
  });
}
