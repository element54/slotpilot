// Logic of the statistics page: the filter (period and track profile) as
// the service takes it, the series of its charts (the best lap per race
// day with the best so far, how evenly a driver lapped per day) and the
// reaction times of the key figures. The service works the figures out
// from the saved results.

import type {
  ResultProfile,
  StatisticsFigures,
  StatisticsLapPoint,
  StatisticsPeriod,
  StatisticsRange,
  StatisticsSpreadPoint,
} from './api';
import { formatSeconds, pad } from './format';
import { niceScale, type TimeScale } from './analysis';
import type { MessageKey, Params } from './i18n';
import { pageUrl } from './menu';
import { isForeignTrack } from './series';

/** The tabs of the statistics page: every driver (and saved team), every
 * car, a comparison of two drivers, and how much went on at the track. */
export const statisticsTabs = ['drivers', 'cars', 'compare', 'activity'] as const;
export type StatisticsTab = (typeof statisticsTabs)[number];

/** The periods offered: every result, those the service knows by name, or
 * dates chosen. */
export const periods = [
  'all',
  'this_month',
  'last_month',
  'this_year',
  'last_year',
  'last_12_months',
  'custom',
] as const satisfies readonly ('all' | 'custom' | StatisticsPeriod)[];
export type Period = (typeof periods)[number];

/** What the statistics count, as chosen on the page. */
export interface StatisticsFilter {
  period: Period;
  /** For `custom`: the first and last day counted, `YYYY-MM-DD` in local
   * time; empty for open. */
  from: string;
  to: string;
  /** A track profile's id; empty for every track. */
  track: string;
  /** A series' id; empty for every result. */
  series: string;
}

export const noFilter: StatisticsFilter = {
  period: 'all',
  from: '',
  to: '',
  track: '',
  series: '',
};

/** What the statistics call each of `tracks`, by its id: its name, and a
 * track of another installation that another one here or there has too gets
 * a number, so both can be told apart. */
export function trackNames(tracks: readonly ResultProfile[]): Map<string, string> {
  const foreign = (track: ResultProfile) => Number(isForeignTrack(track.id));
  const taken = new Set<string>();
  const names = new Map<string, string>();
  for (const track of [...tracks].sort(
    (a, b) => foreign(a) - foreign(b) || a.id.localeCompare(b.id),
  )) {
    let name = track.name;
    for (let number = 2; foreign(track) && taken.has(name); number += 1) {
      name = `${track.name} (${number})`;
    }
    taken.add(name);
    names.set(track.id, name);
  }
  return names;
}

/** `date` in UTC as the service takes an instant: `2026-01-01T00:00:00Z`. */
export function utcInstant(date: Date): string {
  return date.toISOString().replace(/\.\d+Z$/, 'Z');
}

/** Local midnight of `day` (`YYYY-MM-DD`), `days` later; `null` for no day. */
function midnight(day: string, days = 0): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (match === null) return null;
  return new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]) + days);
}

/** The period of `filter` at `now` as instants in UTC, from the local days
 * (the last day counted whole), for what takes no period by name (the lap
 * log). */
export function periodInstants(
  { period, from, to }: Pick<StatisticsFilter, 'period' | 'from' | 'to'>,
  now: Date,
): { from?: string; to?: string } {
  const [year, month] = [now.getFullYear(), now.getMonth()];
  const span = (begin: Date | null, end: Date | null = null) => ({
    ...(begin === null ? {} : { from: utcInstant(begin) }),
    ...(end === null ? {} : { to: utcInstant(end) }),
  });
  switch (period) {
    case 'all':
      return {};
    case 'this_month':
      return span(new Date(year, month, 1));
    case 'last_month':
      return span(new Date(year, month - 1, 1), new Date(year, month, 1));
    case 'this_year':
      return span(new Date(year, 0, 1));
    case 'last_year':
      return span(new Date(year - 1, 0, 1), new Date(year, 0, 1));
    case 'last_12_months':
      return span(new Date(year - 1, month, now.getDate()));
    case 'custom':
      return span(midnight(from), midnight(to, 1));
  }
}

/** What `filter` asks the service for: the period by its name, so that the
 * service's calendar decides, or the days chosen as instants; the track and
 * the series. */
export function statisticsRange(filter: StatisticsFilter): StatisticsRange {
  const { period, track, series } = filter;
  const range: StatisticsRange =
    period === 'all' || period === 'custom' ? periodInstants(filter, new Date()) : { period };
  if (track !== '') range.track = track;
  if (series !== '') range.series = Number(series);
  return range;
}

/** The local day a run began on, `YYYY-MM-DD`. */
export function localDay(startedAt: string): string {
  const date = new Date(startedAt);
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** A value of a chart on a race day. */
export interface DayValue {
  day: string;
  value: number;
}

/** The best lap of each race day on `track`, on `lane` only if given
 * (counted from 1), oldest first. */
export function bestPerDay(
  points: readonly StatisticsLapPoint[],
  track: string,
  lane: number | null,
): DayValue[] {
  const best = new Map<string, number>();
  for (const point of points) {
    if (point.track !== track || (lane !== null && point.lane !== lane)) continue;
    const day = localDay(point.started_at);
    const held = best.get(day);
    if (held === undefined || point.time_s < held) best.set(day, point.time_s);
  }
  return [...best]
    .map(([day, value]) => ({ day, value }))
    .sort((a, b) => a.day.localeCompare(b.day));
}

/** The best so far on each day of `series`: a value only where it got
 * better, for a step line. */
export function runningBest(series: readonly DayValue[]): DayValue[] {
  const steps: DayValue[] = [];
  for (const point of series) {
    const last = steps.at(-1);
    if (last === undefined || point.value < last.value) steps.push(point);
  }
  return steps;
}

/** The mean spread of each race day, of the runs on `track` (`''`: every
 * track), oldest first. */
export function meanSpreadPerDay(
  points: readonly StatisticsSpreadPoint[],
  track: string,
): DayValue[] {
  const days = new Map<string, number[]>();
  for (const point of points) {
    if (track !== '' && point.track !== track) continue;
    const day = localDay(point.started_at);
    days.set(day, [...(days.get(day) ?? []), point.spread_s]);
  }
  return [...days]
    .map(([day, values]) => ({
      day,
      value:
        Math.round((values.reduce((sum, value) => sum + value, 0) / values.length) * 1e6) / 1e6,
    }))
    .sort((a, b) => a.day.localeCompare(b.day));
}

/** The track profiles `points` were driven on, as `tracks` names them (by
 * name), else by their id. */
export function tracksOf(
  points: readonly { track: string }[],
  tracks: readonly ResultProfile[],
): ResultProfile[] {
  const ids = [...new Set(points.map((point) => point.track))];
  return ids
    .map((id) => tracks.find((track) => track.id === id) ?? { id, name: id })
    .sort((a, b) => a.name.localeCompare(b.name) || a.id.localeCompare(b.id));
}

/** The lanes driven on `track`, counted from 1, in order. */
export function lanesOn(points: readonly StatisticsLapPoint[], track: string): number[] {
  const lanes = points
    .filter((point) => point.track === track && point.lane !== null)
    .map((point) => point.lane as number);
  return [...new Set(lanes)].sort((a, b) => a - b);
}

/** The track a chart shows: the one picked there if it has laps, else the
 * one the filter chose, else the first with laps; `''` without any. */
export function chartTrack(
  picked: string,
  filtered: string,
  available: readonly ResultProfile[],
): string {
  const has = (id: string) => id !== '' && available.some((track) => track.id === id);
  if (has(picked)) return picked;
  if (has(filtered)) return filtered;
  return available[0]?.id ?? '';
}

/** Steps for axes of small values, such as spreads. */
const FINE_STEPS = [0.001, 0.002, 0.005, 0.01, 0.02, 0.025, 0.05, 0.1, 0.2, 0.25, 0.5, 1, 2, 5, 10];

/** An axis for every value of `series`, in round steps. */
export function valueScale(series: readonly (readonly DayValue[])[]): TimeScale {
  const values = series.flat().map((point) => point.value);
  if (values.length === 0) return { min: 0, max: 1, step: 0.5 };
  return niceScale(Math.min(...values), Math.max(...values), FINE_STEPS);
}

/** Days since 1970 of `day` (`YYYY-MM-DD`), for the date axis. */
export function dayNumber(day: string): number {
  return Math.round(Date.parse(`${day}T00:00:00Z`) / 86_400_000);
}

/** The first and last day of `series`; `null` without any. */
export function dayRange(series: readonly (readonly DayValue[])[]): [string, string] | null {
  const days = series
    .flat()
    .map((point) => point.day)
    .sort();
  return days.length === 0 ? null : [days[0], days[days.length - 1]];
}

/** The horizontal position of `day` on a chart `width` wide from `first`
 * to `last`; a chart of one day has it in the middle. */
export function dayX(day: string, [first, last]: [string, string], width: number): number {
  const span = dayNumber(last) - dayNumber(first);
  if (span === 0) return width / 2;
  return Math.round(((dayNumber(day) - dayNumber(first)) * width * 10) / span) / 10;
}

/** The vertical position of `value` on a chart `height` high: small
 * values low. */
export function valueY(value: number, scale: TimeScale, height: number): number {
  const share = (scale.max - value) / (scale.max - scale.min);
  return Math.round(Math.min(1, Math.max(0, share)) * height * 10) / 10;
}

/** An SVG path through `series`; as steps (`step`) it holds each value
 * until the next and on to the end of the chart. */
export function seriesPath(
  series: readonly DayValue[],
  scale: TimeScale,
  days: [string, string],
  width: number,
  height: number,
  step = false,
): string {
  const parts: string[] = [];
  series.forEach((point, index) => {
    const x = dayX(point.day, days, width);
    const y = valueY(point.value, scale, height);
    if (index === 0) parts.push(`M${x} ${y}`);
    else if (step) parts.push(`H${x}V${y}`);
    else parts.push(`L${x} ${y}`);
  });
  if (step && series.length > 0) parts.push(`H${width}`);
  return parts.join('');
}

/** The days written on the date axis: the first, the last and up to four
 * evenly between, never two the same. */
export function dayTicks([first, last]: [string, string]): string[] {
  const start = dayNumber(first);
  const span = dayNumber(last) - start;
  const count = Math.min(5, span);
  const ticks = new Set<string>([first]);
  for (let index = 1; index < count; index += 1) {
    const day = new Date((start + Math.round((span * index) / count)) * 86_400_000);
    ticks.add(day.toISOString().slice(0, 10));
  }
  ticks.add(last);
  return [...ticks];
}

/** The key figures side by side for the comparison, each with which
 * driver leads it (`0`, `1` or `null` for a tie). */
export const compared = ['races', 'wins', 'podiums', 'disqualified', 'laps'] as const;
export type ComparedFigure = (typeof compared)[number];

export function leader(
  figure: ComparedFigure,
  first: StatisticsFigures,
  second: StatisticsFigures,
): 0 | 1 | null {
  if (first[figure] === second[figure]) return null;
  // Fewer disqualifications lead.
  const firstMore = first[figure] > second[figure];
  return figure === 'disqualified' ? (firstMore ? 1 : 0) : firstMore ? 0 : 1;
}

/** The faster of two best laps, `0`, `1` or `null` for a tie or one
 * missing. */
export function fasterLap(first: number | null, second: number | null): 0 | 1 | null {
  if (first === null || second === null || first === second) return null;
  return first < second ? 0 : 1;
}

/** A reaction-time tile of the key figures: the best or the mean
 * reaction time at the start, as a time. */
export interface ReactionTile {
  id: 'best' | 'mean';
  value: string;
}

/** The reaction-time tiles of `figures`; none without any reaction time
 * (no start through a start mode, or results saved before they were
 * kept). */
export function reactionTiles(figures: StatisticsFigures): ReactionTile[] {
  if (figures.best_reaction_s === null || figures.mean_reaction_s === null) return [];
  return [
    { id: 'best', value: formatSeconds(figures.best_reaction_s) },
    { id: 'mean', value: formatSeconds(figures.mean_reaction_s) },
  ];
}

/** What has statistics of its own. */
export type StatisticsSubject = 'driver' | 'car' | 'team';

/** The address of the statistics of a driver, car or saved team. */
export function statisticsUrl(kind: StatisticsSubject, id: number): string {
  return pageUrl('statistics', { kind, id: String(id) });
}

/** Whether a click on a link opens it in this page: the main button, no
 * key held (else the browser opens it as asked, e.g. in a new tab). */
export function opensHere(
  event: Pick<MouseEvent, 'button' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>,
): boolean {
  return event.button === 0 && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey;
}
