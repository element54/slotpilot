// Logic of the lap log page: its filter as the service takes it, and the
// words for what a lap was driven in and what became of it.

import type {
  LapKind,
  LapOrigin,
  LapPeriod,
  LapProfile,
  LapRange,
  LapState,
  LoggedLap,
} from './api';
import { formatNumber } from './format';
import type { MessageKey, Translate } from './i18n';
import { withName } from './results';
import { noFilter, statisticsRange, type Period } from './statistics';

export const lapTabs = ['laps', 'passes'] as const;
export type LapTab = (typeof lapTabs)[number];

export const lapKinds: readonly LapKind[] = ['practice', 'qualifying', 'race', 'mini', 'free'];

export const lapStates: readonly LapState[] = [
  'counted',
  'deducted',
  'discarded',
  'restarted',
  'deleted',
  'free',
  'under_way',
];

export const lapOrigins: readonly LapOrigin[] = ['measured', 'taken_over', 'imported'];

/** The choice of the driver filter for laps nobody is known to have
 * driven. */
export const UNKNOWN_DRIVER = 'unknown';

/** Which laps the page shows, as chosen on it; empty for all. */
export interface LapFilter {
  period: Period;
  /** For `custom`: the first and last day, `YYYY-MM-DD` in local time. */
  from: string;
  to: string;
  track: string;
  lane: string;
  driver: string;
  car: string;
  kind: LapKind | '';
  state: LapState | '';
  origin: LapOrigin | '';
}

export const noLapFilter: LapFilter = {
  period: 'all',
  from: '',
  to: '',
  track: '',
  lane: '',
  driver: '',
  car: '',
  kind: '',
  state: '',
  origin: '',
};

/** What `filter` asks the service for, at `now`. */
export function lapRange(filter: LapFilter, now: Date): LapRange {
  const { period, from, to, track } = filter;
  const range: LapRange = { ...statisticsRange({ ...noFilter, period, from, to, track }, now) };
  if (filter.lane !== '') range.lane = Number(filter.lane);
  if (filter.driver !== '') range.driver = filter.driver;
  if (filter.car !== '') range.car = Number(filter.car);
  if (filter.kind !== '') range.kind = filter.kind;
  if (filter.state !== '') range.state = filter.state;
  if (filter.origin !== '') range.origin = filter.origin;
  return range;
}

/** The days `from` to `to` (`YYYY-MM-DD` in local time, both whole) as a
 * period to delete, without `from` everything up to `to`; `null` if that
 * is no period. */
export function lapPeriod(from: string, to: string): LapPeriod | null {
  const range = statisticsRange({ ...noFilter, period: 'custom', from, to }, new Date());
  if (range.to === undefined) return null;
  const begin = range.from ?? '1970-01-01T00:00:00Z';
  return begin < range.to ? { from: begin, to: range.to } : null;
}

const kindText: Record<LapKind, MessageKey> = {
  practice: 'kind.practice',
  qualifying: 'kind.qualifying',
  race: 'kind.race',
  mini: 'kind.mini',
  free: 'lap_log.kind.free',
};

export function lapKindText(kind: LapKind, t: Translate): string {
  return t(kindText[kind]);
}

/** What a lap was driven in, e.g. "Club race · Heat 2" or "Free
 * driving". */
export function lapRunText(lap: LoggedLap, t: Translate): string {
  const run =
    lap.heat === null ? lapKindText(lap.kind, t) : t('meeting.heat', { number: lap.heat });
  return lap.run_name === null ? run : withName(lap.run_name, run, t);
}

/** A way of `mm` millimetres: in metres, from a kilometre on in
 * kilometres. */
export function distanceText(mm: number, language: string): string {
  return mm < 1_000_000
    ? `${formatNumber(mm / 1_000, language, 1)} m`
    : `${formatNumber(mm / 1_000_000, language, 1)} km`;
}

/** The names of the tracks by their id. */
export function trackNames(tracks: readonly LapProfile[]): Map<string, string> {
  return new Map(tracks.map((track) => [track.id, track.name]));
}

const reasons = [
  'too_soon',
  'out_of_order',
  'paused',
  'after_finish',
  'empty_tank',
  'not_in_run',
  'disqualified',
  'worn_tires',
  'knocked_out',
  'before_green',
  'removed',
] as const;

/** Why passes did not count; a reason of a newer service as it is. */
export function reasonText(reason: string, t: Translate): string {
  const known = reasons.find((name) => name === reason);
  return known === undefined ? reason : t(`lap_log.reason.${known}`);
}
