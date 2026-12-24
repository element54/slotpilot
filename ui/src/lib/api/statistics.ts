// The statistics of drivers, cars and saved teams.

import type { operations } from '../api-types';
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

/** How much went on at the track, from `GET /api/statistics/activity`. */
export type Activity = Schemas['Activity'];
export type ActivityDays = Schemas['ActivityDays'];
export type ActivityDistance = Schemas['ActivityDistance'];
export type ActivityPoint = Schemas['ActivityPoint'];
export type ActivityRace = Schemas['ActivityRace'];
export type ActivityStarter = Schemas['ActivityStarter'];
export type ActivityTotals = Schemas['ActivityTotals'];
export type WinningStreak = Schemas['WinningStreak'];

/** A period the service knows by name, by the calendar of its time zone. */
export type StatisticsPeriod = NonNullable<
  NonNullable<operations['getStatistics']['parameters']['query']>['period']
>;

/** Which saved results the statistics count: runs started in `period`, or
 * from `from` and before `to` (instants in UTC, `2026-01-01T00:00:00Z`), on
 * track profile `track`; each open when left out. */
export interface StatisticsRange {
  /** Not together with `from` or `to`. */
  period?: StatisticsPeriod;
  from?: string;
  to?: string;
  track?: string;
  /** A series' id: only the results assigned to its rounds. */
  series?: number;
}

/** `range` and `more` as the query of an address, with its `?`; empty for
 * nothing. */
export function rangeQuery(range: StatisticsRange, more: Record<string, string> = {}): string {
  const query = new URLSearchParams(more);
  if (range.period !== undefined) query.set('period', range.period);
  if (range.from !== undefined) query.set('from', range.from);
  if (range.to !== undefined) query.set('to', range.to);
  if (range.track !== undefined) query.set('track', range.track);
  if (range.series !== undefined) query.set('series', String(range.series));
  const text = query.toString();
  return text === '' ? '' : `?${text}`;
}
