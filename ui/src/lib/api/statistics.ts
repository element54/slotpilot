// The statistics of drivers, cars and saved teams.

import { ResultsApi } from './results';
import type { Schemas } from './schemas';

/** The key figures of every driver, car and saved team, from
 * `GET /api/statistics`. */
export type StatisticsOverview = Schemas['StatisticsOverview'];
export type StatisticsFigures = Schemas['StatisticsFigures'];
export type StatisticsDriverRow = Schemas['StatisticsDriverRow'];
export type StatisticsCarRow = Schemas['StatisticsCarRow'];
export type StatisticsTeamRow = Schemas['StatisticsTeamRow'];
export type StatisticsBestLap = Schemas['StatisticsBestLap'];
/** The best lap of a run on one lane. */
export type StatisticsLapPoint = Schemas['StatisticsLapPoint'];
/** How evenly a driver lapped in a run. */
export type StatisticsSpreadPoint = Schemas['StatisticsSpreadPoint'];
export type DriverStatistics = Schemas['DriverStatistics'];
export type CarStatistics = Schemas['CarStatistics'];
export type TeamStatistics = Schemas['TeamStatistics'];
export type Duel = Schemas['Duel'];

/** Which saved results the statistics count: runs started from `from` and
 * before `to` (instants in UTC, `2026-01-01T00:00:00Z`) on track profile
 * `track`; each open when left out. */
export interface StatisticsRange {
  from?: string;
  to?: string;
  track?: string;
  /** A series' id: only the results assigned to its rounds. */
  series?: number;
}

/** `range` and `more` as the query of an address, with its `?`; empty for
 * nothing. */
function rangeQuery(range: StatisticsRange, more: Record<string, string> = {}): string {
  const query = new URLSearchParams(more);
  if (range.from !== undefined) query.set('from', range.from);
  if (range.to !== undefined) query.set('to', range.to);
  if (range.track !== undefined) query.set('track', range.track);
  if (range.series !== undefined) query.set('series', String(range.series));
  const text = query.toString();
  return text === '' ? '' : `?${text}`;
}

export class StatisticsApi extends ResultsApi {
  /** The key figures of every driver, car and saved team in `range`;
   * needs no login. */
  statistics(range: StatisticsRange): Promise<StatisticsOverview> {
    return this.request('GET', `/api/statistics${rangeQuery(range)}`);
  }

  /** A driver's statistics in `range`; needs no login. */
  driverStatistics(id: number, range: StatisticsRange): Promise<DriverStatistics> {
    return this.request('GET', `/api/statistics/drivers/${id}${rangeQuery(range)}`);
  }

  /** A car's statistics in `range`; needs no login. */
  carStatistics(id: number, range: StatisticsRange): Promise<CarStatistics> {
    return this.request('GET', `/api/statistics/cars/${id}${rangeQuery(range)}`);
  }

  /** A saved team's statistics in `range`; needs no login. */
  teamStatistics(id: number, range: StatisticsRange): Promise<TeamStatistics> {
    return this.request('GET', `/api/statistics/teams/${id}${rangeQuery(range)}`);
  }

  /** The duel record of two drivers in `range`; needs no login. */
  duel(first: number, second: number, range: StatisticsRange): Promise<Duel> {
    const ids = { first: String(first), second: String(second) };
    return this.request('GET', `/api/statistics/duel${rangeQuery(range, ids)}`);
  }
}
