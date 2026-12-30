// The analysis page of a saved result: every lap time of the run per lane
// as a chart, the figures of each driver and the race events. Its data is a
// result in the `slotpilot.result` format. The event log and the results
// share its event texts.

import { shownName } from './driverNames';
import type {
  ResultCorrection,
  ResultDriver,
  ResultEntry,
  ResultEvent,
  ResultPenalty,
} from './api';
import { formatLapTime, formatStand } from './format';
import { formatModelSpeed } from './timing';
import type { Params, Translate } from './i18n';
import { correctionText } from './corrections';
import { resultPenaltyText } from './penalties';
import { laneShown } from './lanes';
import { currentHeat } from './meeting';
import { pageUrl } from './menu';
import { inGroups } from './results';
import { teamDrivers } from './teams';
import { DISTURBED_FACTOR, median, timesAtPace } from './lapTimeChart';
import type { Snapshot } from './protocol';

export {
  chartPath,
  lapTicks,
  lapX,
  niceScale,
  timesAtPace,
  timeScale,
  timeTicks,
  timeY,
  type TimeScale,
} from './lapTimeChart';

/** The address of the analysis of saved result `result`. */
export function analysisUrl(result: number): string {
  return `${pageUrl('analysis')}?result=${result}`;
}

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

/** The entry whose driver drove on track lane `lane` (0-based), in a
 * qualifying of several runs in the run `run` (from 1) of an event, in a
 * practice whose drivers changed in its stint. */
export function entryOn(
  entries: readonly ResultEntry[],
  lane: number,
  run?: number,
): ResultEntry | undefined {
  return entries.find((entry) =>
    run !== undefined && entry.runs
      ? entry.runs.some((drive) => drive.run === run && drive.lane === lane + 1)
      : entry.lane === lane + 1,
  );
}

/** How the lines of the lap time chart are dashed: enough for the drivers
 * of a qualifying who had the same lane, and so its colour, one after the
 * other; each short enough to show in the legend. */
const DASHES = ['', '10 6', '2 5', '14 5 3 5', '2 10', '10 3 2 3 2 3', '5 3', '18 6'];

/** The dashes of each line, by the `lanes` (and so colours) of the lines in
 * order: every line its own while they last, then no two of a lane alike. */
export function lineDashes(lanes: readonly number[]): string[] {
  const used = new Set<string>();
  return lanes.map((lane, index) => {
    const own = DASHES.map((_, step) => DASHES[(index + step) % DASHES.length]);
    const dash = own.find((dash) => !used.has(`${lane} ${dash}`)) ?? own[0];
    used.add(`${lane} ${dash}`);
    return dash;
  });
}

/** A driver's figures, in seconds. */
interface LapStats {
  best: number | null;
  /** Of the laps that were not disturbed. */
  average: number | null;
  laps: number;
}

/** The figures of the laps `lapTimes`; those `offPace` names count as laps
 * only. */
export function lapStats(lapTimes: number[], offPace?: readonly number[]): LapStats {
  const laps = lapTimes.length;
  const times = timesAtPace(lapTimes, offPace).filter((time) => time !== null);
  const usual = median(times);
  if (usual === null) return { best: null, average: null, laps };
  const clean = times.filter((time) => time <= usual * DISTURBED_FACTOR);
  const average = clean.reduce((sum, time) => sum + time, 0) / clean.length;
  return { best: Math.min(...times), average, laps };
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

/** The track lane an event is about, counted from 0, the first of several;
 * `null` for the whole race. A chaos button stops every lane, whichever
 * lane it has. */
export function eventLane(event: ResultEvent): number | null {
  if (event.lane === null || PAUSES.includes(event.kind)) return null;
  return event.lane - 1;
}

/** The numbers of the lanes an event names, counted from 1: several for a
 * chaos button or switch that they share, none for the whole race. */
export function laneNumbers(event: ResultEvent): number[] {
  return event.lanes ?? (event.lane === null ? [] : [event.lane]);
}

/** The race events the analysis lists; the rest of the event log (passes,
 * commands, start lights, track power, connection) is for the log page. */
const RACE_EVENTS: readonly ResultEvent['kind'][] = [
  'pause',
  'chaos',
  'connection_lost',
  'false_start',
  'reaction',
  'lane_green',
  'time_up',
  'personal_best',
  'fastest_lap',
  'track_record',
  'top_speed',
  'pit_stop',
  'driver_change',
  'put_on_lane',
  'taken_off_lane',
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
  if (eventLane(event) === null) return true;
  return laneNumbers(event).some((number) => laneShown(number - 1, lanes));
}

/** A race event as the list says it, with its lap; `name` names a track
 * lane counted from 0. */
export function eventText(
  event: ResultEvent,
  name: (lane: number, run?: number) => string,
  t: Translate,
  penalties: readonly ResultPenalty[] = [],
  corrections: readonly ResultCorrection[] = [],
  entries: readonly ResultEntry[] = [],
): string {
  return t('analysis.event_lap', {
    lap: event.lap,
    text: eventLabel(event, name, t, penalties, corrections, entries),
  });
}

/** What happened, without the lap; `name` names a track lane counted
 * from 0, in the event's run (`entryOn`); `penalties` and `corrections` are the result's, to say which
 * penalty or correction an event is about, and `entries` its entries, for
 * the drivers of teams and what its runs are. */
export function eventLabel(
  event: ResultEvent,
  name: (lane: number, run?: number) => string,
  t: Translate,
  penalties: readonly ResultPenalty[] = [],
  corrections: readonly ResultCorrection[] = [],
  entries: readonly ResultEntry[] = [],
): string {
  const lane = eventLane(event);
  const eventDriver = teamDrivers(entries).find((d) => d.id === event.driver);
  const params: Params = {
    name: lane === null ? '' : name(lane, event.run),
    time: formatLapTime(event.time_s === null ? null : Math.round(event.time_s * 1_000)),
    position: event.position ?? 0,
    duration: event.duration_s === null ? '' : formatStand(Math.round(event.duration_s * 1_000)),
    sector: event.sector ?? 0,
    speed: event.speed_m_s === undefined ? '' : formatModelSpeed(event.speed_m_s),
    driver: eventDriver ? shownName(eventDriver) : '',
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
    (event.kind === 'chaos' || event.kind === 'chaos_off') && event.lanes
      ? t(`analysis.event.${event.kind}_lanes`, { lanes: event.lanes.join(', ') })
      : event.kind === 'chaos' && event.lane !== null
        ? t('analysis.event.chaos_lane', { lane: event.lane })
        : event.kind === 'chaos_off' && event.lane === null
          ? t('analysis.event.chaos_off_general')
          : event.kind === 'tire_change' && event.tires === 'rain'
            ? t('analysis.event.tire_change_rain', params)
            : event.kind === 'rain_warning' && event.tires === 'slick'
              ? t('analysis.event.rain_warning_dry', params)
              : event.kind === 'heat_discarded' && event.run !== undefined
                ? t(`analysis.event.${inGroups(entries) ? 'group' : 'run'}_discarded`)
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
    currentHeat(snapshot),
    snapshot.qualifying.run,
  ]);
}
