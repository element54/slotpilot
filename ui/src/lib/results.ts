// Logic of the results page: titles, lengths, times and grouping.

import type { EntryConsistency, ResultEntry, ResultLength, ResultSummary } from './api';
import { formatClock, formatLapTime } from './format';
import type { Translate } from './i18n';

/** What a result is of, e.g. "Race in heats: heat 3". */
export function resultTitle(
  result: Pick<ResultSummary, 'kind' | 'heat' | 'mini'>,
  t: Translate,
): string {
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

/** Seconds as a lap time, `–` if none. */
export function formatSeconds(seconds: number | null): string {
  return formatLapTime(seconds === null ? null : Math.round(seconds * 1_000));
}

/** A spread of lap times (their standard deviation) in seconds: `±0.049`;
 * `–` for none, as for a driver not rated (fewer than five laps counted). */
export function formatSpread(seconds: number | null | undefined): string {
  return seconds === null || seconds === undefined ? '–' : `±${formatSeconds(seconds)}`;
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
}

/** Every lap with the best one marked. */
export function markedLapTimes(times: number[]): LapTime[] {
  const best = times.length > 0 ? Math.min(...times) : null;
  let marked = false;
  return times.map((time, index) => {
    const isBest = !marked && time === best;
    if (isBest) marked = true;
    return { lap: index + 1, time, best: isBest };
  });
}
