// The analysis page of a saved result: every lap time of the run per lane
// as a chart, the figures of each driver and the race events. Its data is a
// result in the `slotpilot.result` format. The event log and the results
// share its event texts.

import type {
  ResultCorrection,
  ResultDriver,
  ResultEntry,
  ResultEvent,
  ResultPenalty,
} from './api';
import { formatLapTime } from './format';
import { formatModelSpeed } from './timing';
import type { Params, Translate } from './i18n';
import { correctionText } from './corrections';
import { resultPenaltyText } from './penalties';
import { laneShown } from './lanes';
import { pageUrl } from './menu';
import type { Snapshot } from './protocol';

/** The address of the analysis of saved result `result`. */
export function analysisUrl(result: number): string {
  return `${pageUrl('analysis')}?result=${result}`;
}

/** Laps this much slower than a lane's usual lap were disturbed (a pause,
 * an off, a stop to refuel): they are left out of the average, and the
 * chart cuts them off at the top. How even the laps were is the service's
 * consistency rating instead. */
const DISTURBED_FACTOR = 1.3;

/** A result's row on a track lane, counted from 0. */
interface AnalysisEntry {
  lane: number;
  entry: ResultEntry;
}

/** The rows of `entries` on the chosen lanes (`null`: all), by lane. */
export function analysisEntries(entries: ResultEntry[], lanes: number[] | null): AnalysisEntry[] {
  return entries
    .filter((entry): entry is ResultEntry & { lane: number } => entry.lane !== null)
    .map((entry) => ({ lane: entry.lane - 1, entry }))
    .filter(({ lane }) => lanes === null || lanes.includes(lane))
    .sort((a, b) => a.lane - b.lane);
}

function median(values: number[]): number | null {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

/** A driver's figures, in seconds. */
interface LapStats {
  best: number | null;
  /** Of the laps that were not disturbed. */
  average: number | null;
  laps: number;
}

export function lapStats(times: number[]): LapStats {
  const usual = median(times);
  if (usual === null) return { best: null, average: null, laps: 0 };
  const clean = times.filter((time) => time <= usual * DISTURBED_FACTOR);
  const average = clean.reduce((sum, time) => sum + time, 0) / clean.length;
  return { best: Math.min(...times), average, laps: times.length };
}

/** The lap time axis, in seconds: from `min` up to `max` in `step`s. */
export interface TimeScale {
  min: number;
  max: number;
  step: number;
}

/** Round steps the time axis may use. */
const TIME_STEPS = [0.1, 0.2, 0.25, 0.5, 1, 2, 5, 10, 20, 30, 60, 120];
/** The most steps the time axis has. */
const MAX_TIME_STEPS = 4;

/** A time axis for the lap times of all lanes: from the fastest lap to the
 * slowest that was not disturbed, in round steps. */
export function timeScale(lanes: number[][]): TimeScale {
  const all = lanes.flat();
  const usual = median(all);
  if (usual === null) return { min: 0, max: 10, step: 5 };
  const low = Math.min(...all);
  const high = Math.max(low, Math.min(Math.max(...all), usual * DISTURBED_FACTOR));
  return niceScale(low, high);
}

/** An axis from `low` to `high` in round steps, the smallest of `steps`
 * that needs no more than four of them. */
export function niceScale(low: number, high: number, steps = TIME_STEPS): TimeScale {
  // Float steps: round to the millisecond before comparing.
  const at = (value: number) => Math.round(value * 1_000) / 1_000;
  for (const step of steps) {
    const min = at(Math.floor(at(low / step)) * step);
    let max = at(Math.ceil(at(high / step)) * step);
    if (max === min) max = at(min + step);
    if (Math.round((max - min) / step) <= MAX_TIME_STEPS) return { min, max, step };
  }
  const step = steps[steps.length - 1];
  return { min: Math.floor(low / step) * step, max: Math.ceil(high / step) * step + step, step };
}

/** The seconds written at the steps of the time axis, slowest first. */
export function timeTicks(scale: TimeScale): number[] {
  const count = Math.round((scale.max - scale.min) / scale.step);
  return Array.from(
    { length: count + 1 },
    (_, index) => Math.round((scale.max - index * scale.step) * 1_000) / 1_000,
  );
}

/** Round steps between the labelled laps. */
const LAP_STEPS = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1_000];
/** The most labelled laps, besides the first and the last. */
const MAX_LAP_TICKS = 6;

/** The laps labelled on the lap axis of a chart up to lap `laps`: the
 * first, round ones and the last. */
export function lapTicks(laps: number): number[] {
  if (laps <= 1) return [1];
  const step = LAP_STEPS.find((candidate) => laps / candidate <= MAX_LAP_TICKS) ?? laps;
  const ticks = new Set([1]);
  for (let lap = step; lap < laps; lap += step) {
    if (laps - lap >= step / 2) ticks.add(lap);
  }
  ticks.add(laps);
  return [...ticks];
}

const round = (value: number) => Math.round(value * 10) / 10 + 0;

/** The horizontal position of lap `lap` (counted from 1) on a chart
 * `width` wide showing `laps` laps. */
export function lapX(lap: number, laps: number, width: number): number {
  return laps <= 1 ? 0 : round(((lap - 1) * width) / (laps - 1));
}

/** The vertical position of a lap of `time` seconds on a chart `height`
 * high: fast laps low, held at the edges. */
export function timeY(time: number, scale: TimeScale, height: number): number {
  const share = (scale.max - time) / (scale.max - scale.min);
  return round(Math.min(1, Math.max(0, share)) * height);
}

/** An SVG path through the lap times of one lane. */
export function chartPath(
  times: number[],
  scale: TimeScale,
  laps: number,
  width: number,
  height: number,
): string {
  return times
    .map(
      (time, index) =>
        `${index === 0 ? 'M' : 'L'}${lapX(index + 1, laps, width)} ${timeY(time, scale, height)}`,
    )
    .join('');
}

const PAUSES: readonly ResultEvent['kind'][] = ['pause', 'chaos', 'connection_lost'];

/** A lap during which the run stood still. */
interface PauseLap {
  lap: number;
  /** A chaos button stopped it. */
  chaos: boolean;
}

/** The laps with a pause, for the chart: the leader's lap at the time. */
export function pauseLaps(events: ResultEvent[]): PauseLap[] {
  return events
    .filter((event) => PAUSES.includes(event.kind))
    .map((event) => ({ lap: event.lap, chaos: event.kind === 'chaos' }));
}

/** The track lane an event is about, counted from 0; `null` for the
 * whole race. A chaos button stops every lane, whichever lane it has. */
export function eventLane(event: ResultEvent): number | null {
  if (event.lane === null || PAUSES.includes(event.kind)) return null;
  return event.lane - 1;
}

/** The race events the analysis lists; the rest of the event log (passes,
 * commands, start lights, track power, connection) is for the log page. */
const RACE_EVENTS: readonly ResultEvent['kind'][] = [
  'pause',
  'chaos',
  'connection_lost',
  'false_start',
  'time_up',
  'personal_best',
  'fastest_lap',
  'track_record',
  'top_speed',
  'pit_stop',
  'driver_change',
  'stint_too_long',
  'too_few_changes',
  'driving_share_short',
  'lead_change',
  'final_lap',
  'finished',
  'knockout_warning',
  'knocked_out',
  'fuel_low',
  'fuel_empty',
  'tires_low',
  'tires_worn',
  'tire_change',
  'rain_warning',
  'rain_start',
  'rain_end',
  'penalty',
  'penalty_revoked',
  'stop_and_go_served',
  'stop_and_go_replaced',
  'correction',
  'correction_revoked',
  'refuel',
];

/** Whether the analysis lists `event` among the race events. */
function isRaceEvent(event: ResultEvent): boolean {
  return RACE_EVENTS.includes(event.kind);
}

/** The race events of the chosen lanes (`null`: all) and of the whole race. */
export function shownEvents(events: ResultEvent[], lanes: number[] | null): ResultEvent[] {
  return events.filter((event) => isRaceEvent(event) && isForLanes(event, lanes));
}

/** Whether `event` is about one of `lanes` (`null`: all) or the whole race. */
export function isForLanes(event: ResultEvent, lanes: number[] | null): boolean {
  return laneShown(eventLane(event), lanes);
}

/** Seconds of standing still, with one decimal. */
const formatDuration = (seconds: number) => (Math.round(seconds * 10) / 10).toFixed(1);

/** A race event as the list says it, with its lap; `name` names a track
 * lane counted from 0. */
export function eventText(
  event: ResultEvent,
  name: (lane: number) => string,
  t: Translate,
  penalties: readonly ResultPenalty[] = [],
  corrections: readonly ResultCorrection[] = [],
  drivers: readonly ResultDriver[] = [],
): string {
  return t('analysis.event_lap', {
    lap: event.lap,
    text: eventLabel(event, name, t, penalties, corrections, drivers),
  });
}

/** What happened, without the lap; `name` names a track lane counted
 * from 0; `penalties` and `corrections` are the result's, to say which
 * penalty or correction an event is about. */
export function eventLabel(
  event: ResultEvent,
  name: (lane: number) => string,
  t: Translate,
  penalties: readonly ResultPenalty[] = [],
  corrections: readonly ResultCorrection[] = [],
  drivers: readonly ResultDriver[] = [],
): string {
  const lane = eventLane(event);
  const params: Params = {
    name: lane === null ? '' : name(lane),
    time: formatLapTime(event.time_s === null ? null : Math.round(event.time_s * 1_000)),
    position: event.position ?? 0,
    duration: event.duration_s === null ? '' : formatDuration(event.duration_s),
    sector: event.sector ?? 0,
    speed: event.speed_m_s === undefined ? '' : formatModelSpeed(event.speed_m_s),
    driver: drivers.find((d) => d.id === event.driver)?.name ?? '',
    lane: event.lane ?? '',
  };
  const penalty = penalties.find((p) => p.id === event.penalty);
  if (penalty !== undefined && (event.kind === 'penalty' || event.kind === 'penalty_revoked')) {
    return t('analysis.event.penalty_which', {
      text: t(`analysis.event.${event.kind}`, params),
      penalty: resultPenaltyText(penalty.penalty, t),
    });
  }
  const correction = corrections.find((c) => c.id === event.correction);
  if (
    correction !== undefined &&
    (event.kind === 'correction' || event.kind === 'correction_revoked')
  ) {
    return t('analysis.event.correction_which', {
      text: t(`analysis.event.${event.kind}`, params),
      correction: correctionText(correction.correction, t),
    });
  }
  let text =
    event.kind === 'chaos' && event.lane !== null
      ? t('analysis.event.chaos_lane', { lane: event.lane })
      : event.kind === 'chaos_off' && event.lane === null
        ? t('analysis.event.chaos_off_general')
        : event.kind === 'tire_change' && event.tires === 'rain'
          ? t('analysis.event.tire_change_rain', params)
          : event.kind === 'rain_warning' && event.tires === 'slick'
            ? t('analysis.event.rain_warning_dry', params)
            : t(`analysis.event.${event.kind}`, params);
  if (PAUSES.includes(event.kind) && event.duration_s !== null) {
    text = t('analysis.event.stood', { text, duration: params.duration });
  }
  // The device it is about, e.g. whose connection was lost.
  if (event.device) {
    const device = event.device.name.trim() || event.device.id;
    text = t('analysis.event_device', { text, device });
  }
  return text;
}

/** What the analysis of the run under way depends on in a snapshot: it is
 * fetched again when this changes, i.e. after a lap, a pause, a stop to
 * refuel or a new run, but not as the clock runs. */
export function refreshKey(snapshot: Snapshot): string {
  return JSON.stringify([
    snapshot.kind,
    snapshot.state,
    snapshot.standings.map((s) => [s.lane, s.laps, s.fuel?.refuelling ?? null]),
    snapshot.meeting?.current_heat ?? null,
    snapshot.qualifying.run,
  ]);
}
