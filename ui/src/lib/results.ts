// Logic of the results page: titles, lengths, times and grouping.

import type {
  EntryConsistency,
  RaceResult,
  ResultEntry,
  ResultEvent,
  ResultLength,
  ResultSummary,
} from './api';
import { formatClock, formatSeconds } from './format';
import { timesAtPace } from './lapTimeChart';
import type { MessageKey, Translate } from './i18n';
import { laneNumber } from './lanes';

/** What a result is of, e.g. "Race in heats: heat 3"; with the name race
 * control gave its run (`name`, the result's or summary's own `name`, not
 * the document's) first and the heat short, e.g. "Club race · Heat 3". */
export function resultTitle(
  result: Pick<ResultSummary, 'kind' | 'heat' | 'mini'>,
  t: Translate,
  name: string | null = null,
): string {
  if (name) return withName(name, namedPart(result, t), t);
  if (result.mini) return t('kind.mini');
  switch (result.kind) {
    case 'heat': {
      const number = result.heat?.number ?? 0;
      return result.heat?.round === 'final'
        ? t('results.kind.final', { number })
        : t('results.kind.heat', { number });
    }
    case 'meeting':
      return t('results.kind.meeting');
    default:
      return t(`kind.${result.kind}`);
  }
}

/** What a result of a named run is, after the name: the heat short. */
function namedPart(result: Pick<ResultSummary, 'kind' | 'heat' | 'mini'>, t: Translate): string {
  if (result.mini) return t('kind.mini');
  switch (result.kind) {
    case 'heat': {
      const number = result.heat?.number ?? 0;
      return result.heat?.round === 'final'
        ? t('results.part.final', { number })
        : t('results.part.heat', { number });
    }
    case 'meeting':
      return t('results.part.meeting');
    default:
      return t(`kind.${result.kind}`);
  }
}

/** `title` after the name of its run, e.g. "Club race · Race result";
 * `title` alone without a name. */
export function withName(name: string | null | undefined, title: string, t: Translate): string {
  return name ? t('results.title_named', { name, title }) : title;
}

/** Whether `entry` gets the note that the driver did not reach the finish:
 * in a race or a heat with a finish to cross. A knock-out race has none,
 * nor has a race that ended with the metre lap (`metre_lap_end`; results
 * saved before have only the metre laps), where the cars stop wherever they
 * are when the time is up. */
export function missedFinish(
  result: Pick<RaceResult, 'kind' | 'ranking' | 'metre_lap_end'>,
  entry: Pick<ResultEntry, 'finished' | 'disqualified' | 'metre_lap'>,
): boolean {
  return (
    (result.kind === 'race' || result.kind === 'heat') &&
    result.ranking !== 'knockout' &&
    !result.metre_lap_end &&
    entry.metre_lap == null &&
    !entry.finished &&
    !entry.disqualified
  );
}

/** The race profile a result was driven under; a mini race has none. */
export function raceProfileName(
  result: Pick<ResultSummary, 'race_profile' | 'mini'>,
  t: Translate,
): string {
  return result.mini ? t('kind.mini') : result.race_profile.name;
}

/** How long the run was meant to last; empty for open practice. */
export function resultLength(length: ResultLength | null, t: Translate): string {
  if (length === null) return '';
  return length.kind === 'laps'
    ? t('results.laps', { laps: length.laps })
    : formatClock(length.duration_s * 1_000, 'down');
}

/** The index of the most consistent driver of a result: the smallest
 * spread among those rated and not disqualified, of equal ones the better
 * placed; `null` when nobody is rated. `consistency` is in the order of
 * the entries, as the service answers it. */
export function mostConsistent(
  entries: readonly Pick<ResultEntry, 'disqualified'>[],
  consistency: readonly EntryConsistency[],
): number | null {
  let best: number | null = null;
  entries.forEach((entry, index) => {
    const spread = consistency[index]?.spread_s ?? null;
    if (entry.disqualified || spread === null) return;
    if (best === null || spread < (consistency[best].spread_s ?? Infinity)) best = index;
  });
  return best;
}

/** Results grouped by run, in the order the newest of each run comes;
 * within a run newest first, so the overall result leads its heats. */
export function groupRuns(results: ResultSummary[]): ResultSummary[][] {
  const groups = new Map<string, ResultSummary[]>();
  for (const result of results) {
    const group = groups.get(result.run);
    if (group) group.push(result);
    else groups.set(result.run, [result]);
  }
  return [...groups.values()];
}

interface LapTime {
  /** Counting from 1. */
  lap: number;
  time: number;
  /** The driver's best lap. */
  best: boolean;
  /** Its time does not count (`laps_off_pace`). */
  offPace: boolean;
}

/** Every lap with the best one marked, and those `offPace` names. */
export function markedLapTimes(times: number[], offPace: readonly number[] = []): LapTime[] {
  const counting = timesAtPace(times, offPace);
  const best = Math.min(...counting.map((time) => time ?? Infinity));
  const first = counting.indexOf(best);
  return times.map((time, index) => ({
    lap: index + 1,
    time,
    best: index === first,
    offPace: counting[index] === null,
  }));
}

/** Whether the result shows the column of reaction times: when an entry
 * has one, i.e. a start through a start mode timed it. */
export function hasReactions(entries: readonly Pick<ResultEntry, 'reaction_s'>[]): boolean {
  return entries.some((entry) => entry.reaction_s !== undefined);
}

/** The best (shortest) reaction time of the entries, in seconds; `null`
 * for none. */
export function bestReaction(entries: readonly Pick<ResultEntry, 'reaction_s'>[]): number | null {
  const times = entries.flatMap((entry) =>
    entry.reaction_s === undefined ? [] : [entry.reaction_s],
  );
  return times.length === 0 ? null : Math.min(...times);
}

/** A reaction time in seconds as the result writes it, `0.412`; `–` for
 * a driver without one. */
export function formatReaction(seconds: number | undefined): string {
  return formatSeconds(seconds ?? null);
}

/** Whether the result shows the column of start gaps: when an entry has
 * one, i.e. in a pursuit race. */
export function hasStartGaps(entries: readonly Pick<ResultEntry, 'start_gap_s'>[]): boolean {
  return entries.some((entry) => entry.start_gap_s !== undefined);
}

/** A start gap in seconds as the result writes it, `4.200`; `–` for an
 * entry without one. */
export function formatStartGap(seconds: number | undefined): string {
  return formatSeconds(seconds ?? null);
}

/** What a run of a qualifying is called in its result, counting from 1: a
 * group, or where one drove after another the turn. */
export function runTitle(entries: readonly ResultEntry[], run: number, t: Translate): string {
  return inGroups(entries) ? t('qualifying.group', { number: run }) : t('qualifying.run', { run });
}

/** Whether the runs of a qualifying were groups, not one driver after
 * another on the same lane. */
export function inGroups(entries: readonly ResultEntry[]): boolean {
  const seats = entries.flatMap((entry) => entry.runs ?? []);
  return !seats.every(
    (seat, index) =>
      seat.lane === seats[0].lane &&
      !seats.some((other, at) => at !== index && other.run === seat.run),
  );
}

/** What the runs of a qualifying are called over a column of the event log
 * (`eventRun`); `null` where a result has none: in practice an event's
 * `run` is a driver's stint. */
export function runsLabel({ kind, entries }: Driven): MessageKey | null {
  if (kind !== 'qualifying' || !entries.some((entry) => entry.runs)) return null;
  return inGroups(entries) ? 'log.column.group' : 'log.column.run';
}

/** The run of a qualifying `event` was in, as `runTitle` has it. */
export function eventRun(
  { entries }: Driven,
  event: Pick<ResultEvent, 'run'>,
  t: Translate,
): string {
  return event.run === undefined ? '' : runTitle(entries, event.run, t);
}

type Driven = Pick<RaceResult, 'kind' | 'entries'>;

/** The runs of `entry` to choose from for a penalty or a correction, by
 * number and with their lanes; none where it drove once, as then there is
 * nothing to choose. In practice its stints, counted for itself, with the
 * car where it changed. */
export function runChoices(
  { kind, entries }: Driven,
  entry: ResultEntry | undefined,
  t: Translate,
): { run: number; label: string }[] {
  const runs = entry?.runs ?? [];
  if (runs.length < 2) return [];
  return runs.map(({ run, lane, car }, index) => ({
    run,
    label: [
      kind === 'practice' ? t('results.stint', { number: index + 1 }) : runTitle(entries, run, t),
      laneNumber(t, lane),
      ...(car ? [car.name] : []),
    ].join(' · '),
  }));
}

/** The laps of an entry by the runs they were driven in: each run with its
 * title (`null` where it is the only one) and which of the entry's laps it
 * has, from `first` (counting from 1). */
export function lapsByRun(
  driven: Driven,
  entry: ResultEntry,
  t: Translate,
): { title: string | null; first: number; laps: number }[] {
  const choices = runChoices(driven, entry, t);
  if (choices.length === 0) return [{ title: null, first: 1, laps: entry.lap_times_s.length }];
  let first = 1;
  return (entry.runs ?? []).map(({ laps }, index) => {
    const part = { title: choices[index].label, first, laps };
    first += laps;
    return part;
  });
}
