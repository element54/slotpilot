// The event log of a run: everything the service logged, from every pass
// at start/finish to the start lights and the track power, grouped and
// filtered for the log page and shortened for print.

import type { PassStatus, ResultEvent } from './api';
import { formatLapTime, pad } from './format';
import type { Translate } from './i18n';
import { isForLanes, laneNumbers } from './analysis';

/** The groups the log page filters by, in their order. */
export const LOG_GROUPS = [
  'passes',
  'control',
  'penalties',
  'corrections',
  'chaos',
  'lights',
  'power',
  'fuel',
  'tires',
  'timing',
  'race',
] as const;
export type LogGroup = (typeof LOG_GROUPS)[number];

const GROUP_OF: Record<ResultEvent['kind'], LogGroup> = {
  pass: 'passes',
  sector: 'passes',
  sensor_bounce: 'passes',
  sector_time: 'timing',
  speed: 'timing',
  top_speed: 'race',
  reaction: 'race',
  pit_stop: 'fuel',
  driver_change: 'race',
  put_on_lane: 'race',
  taken_off_lane: 'race',
  stint_too_long: 'race',
  too_few_changes: 'race',
  driving_share_short: 'race',
  start: 'control',
  pause: 'control',
  resume: 'control',
  end: 'control',
  discarded: 'control',
  restarted: 'control',
  heat_discarded: 'control',
  chaos: 'chaos',
  chaos_off: 'chaos',
  connection_lost: 'chaos',
  connection_interrupted: 'chaos',
  connection_restored: 'chaos',
  countdown: 'lights',
  lights_out: 'lights',
  lane_green: 'lights',
  countdown_aborted: 'lights',
  false_start: 'lights',
  power_on: 'power',
  power_off: 'power',
  refuel: 'fuel',
  refuel_enter: 'fuel',
  refuel_exit: 'fuel',
  fuel_low: 'fuel',
  fuel_empty: 'fuel',
  tires_low: 'tires',
  tires_worn: 'tires',
  tire_change: 'tires',
  rain_warning: 'tires',
  rain_start: 'tires',
  rain_end: 'tires',
  time_up: 'race',
  personal_best: 'race',
  fastest_lap: 'race',
  track_record: 'race',
  lead_change: 'race',
  final_lap: 'race',
  finished: 'race',
  knockout_warning: 'race',
  knocked_out: 'race',
  penalty: 'penalties',
  penalty_revoked: 'penalties',
  stop_and_go_served: 'penalties',
  stop_and_go_replaced: 'penalties',
  correction: 'corrections',
  correction_revoked: 'corrections',
};

/** The group an event kind is filtered by. */
export function logGroup(kind: ResultEvent['kind']): LogGroup {
  return GROUP_OF[kind];
}

/** Whether a pass counted: it started the timing or completed a lap. */
export function isCounted(status: PassStatus): boolean {
  return status === 'started' || status === 'lap' || status === 'finished' || status === 'penalty';
}

interface LogFilter {
  groups: readonly LogGroup[];
  /** A track lane counted from 0; `null`: every lane. */
  lane: number | null;
  /** The id of a device: only the events about it; `null`: every event. */
  device: string | null;
  /** Of the passes, only those not counted. */
  uncountedOnly: boolean;
}

/** The entries `filter` keeps: of its groups, of its lane and the whole
 * race, and of its device if it names one. */
export function filterLog(events: ResultEvent[], filter: LogFilter): ResultEvent[] {
  return events.filter(
    (event) =>
      filter.groups.includes(logGroup(event.kind)) &&
      isForLanes(event, filter.lane === null ? null : [filter.lane]) &&
      (filter.device === null || event.device?.id === filter.device) &&
      !(filter.uncountedOnly && event.pass !== undefined && isCounted(event.pass)),
  );
}

/** The track lanes the log names, counted from 0, in order. */
export function logLanes(events: ResultEvent[]): number[] {
  const lanes = new Set(events.flatMap((event) => laneNumbers(event).map((number) => number - 1)));
  return [...lanes].sort((a, b) => a - b);
}

/** The devices the log names, each once, in the order they first
 * appear. */
export function logDevices(events: ResultEvent[]): { id: string; name: string }[] {
  const devices = new Map<string, { id: string; name: string }>();
  for (const { device } of events) {
    if (device && !devices.has(device.id)) devices.set(device.id, device);
  }
  return [...devices.values()];
}

/** The race clock to the millisecond, e.g. `01:05.100`, or `1:02:05.000`
 * from an hour; before the start with a minus, e.g. `−00:04.200`. */
export function formatLogClock(seconds: number): string {
  const ms = Math.round(Math.abs(seconds) * 1_000);
  const hours = Math.floor(ms / 3_600_000);
  const clock = `${pad(Math.floor((ms % 3_600_000) / 60_000))}:${pad(Math.floor((ms % 60_000) / 1_000))}.${pad(ms % 1_000, 3)}`;
  return `${seconds < 0 && ms > 0 ? '−' : ''}${hours > 0 ? `${hours}:` : ''}${clock}`;
}

/** What became of a pass, with the lap time it counted, or where a car
 * refuelled; empty for other events. */
export function passDetail(event: ResultEvent, t: Translate): string {
  if (event.place !== undefined) return t(`log.place.${event.place}`);
  if (event.pass === undefined) return '';
  const status = t(`log.pass.${event.pass}`);
  return event.time_s === null
    ? status
    : `${status} · ${formatLapTime(Math.round(event.time_s * 1_000))}`;
}

/** What the printed result leaves out: the passes of start/finish and of
 * timing points, sector times and speeds (listed apart), pit stops (listed
 * apart) and the cars reaching and leaving their refuel points (their
 * stops are listed). */
const NOT_PRINTED: readonly ResultEvent['kind'][] = [
  'pass',
  'sector',
  'sector_time',
  'speed',
  'pit_stop',
  'refuel_enter',
  'refuel_exit',
];

/** The events the printed result lists: all but the passes and the
 * refuel points. */
export function printedEvents(events: ResultEvent[]): ResultEvent[] {
  return events.filter((event) => !NOT_PRINTED.includes(event.kind));
}

/** The address of the log page: the run under way, or saved result
 * `result`. */
export function logUrl(result: number | null): string {
  return result === null ? '/log' : `/log?result=${result}`;
}

/** The saved result named by query string `search`, as the log and the
 * analysis take it; `null`: none (the log shows the run under way). */
export function resultFromSearch(search: string): number | null {
  const value = new URLSearchParams(search).get('result');
  return value !== null && /^\d+$/.test(value) ? Number(value) : null;
}
