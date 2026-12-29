// Logic of the winner screen: once a race or a qualifying is over, every
// race view shows its final classification. Up to three drivers stand on a
// podium; with more, the winner gets a large card beside the list of all.

import { shownName } from '../driverNames';
import { formatLapTime } from '../format';
import type { Translate } from '../i18n';
import { laneNumber } from '../lanes';
import { lapsWithMetreLap } from '../metreLaps';
import type { SeriesKind } from '../api';
import type { Lane, Podium, PodiumEntry, RecordBeaten } from '../protocol';

/** The most drivers the podium shows; with more, the list. */
const PODIUM_PLACES = 3;

type PodiumLayout = 'podium' | 'list';

/** How the winner screen shows `podium`. */
export function podiumLayout(podium: Podium): PodiumLayout {
  return podium.entries.length <= PODIUM_PLACES ? 'podium' : 'list';
}

/** A place on the podium: `step` 1 is the highest; `entry` is `null` where
 * nobody stands. */
interface PodiumStep {
  entry: PodiumEntry | null;
  step: 1 | 2 | 3;
}

/** The podium from left to right: second, first, third; always all three,
 * also with fewer drivers. */
export function podiumSteps(podium: Podium): PodiumStep[] {
  return ([2, 1, 3] as const).map((step) => ({ entry: podium.entries[step - 1] ?? null, step }));
}

/** What `entry` is called: its team, else its driver, else its lane. */
export function entryName(entry: PodiumEntry, t: Translate): string {
  if (entry.team) return entry.team;
  if (entry.driver) return shownName(entry.driver);
  if (entry.driver_unknown) return t('driver.unknown');
  return entry.lane !== null ? laneNumber(t, entry.lane + 1) : '–';
}

/** Who drove the track record of the run: the driver, else the team that
 * drove on its lane, else the lane. Never the winner's name: in a team
 * race another team's driver may have driven it. */
export function recordName(record: RecordBeaten, podium: Podium, t: Translate): string {
  if (record.driver) return shownName(record.driver);
  if (record.lane === null) return '–';
  const team = podium.entries.find((entry) => entry.lane === record.lane)?.team;
  return team ?? laneNumber(t, record.lane + 1);
}

/** The colour of the lane `entry` drove on; without one the accent. */
export function entryColor(entry: PodiumEntry, lanes: readonly Lane[]): string {
  return (entry.lane !== null && lanes[entry.lane]?.color) || 'var(--accent)';
}

/** What stands under a name on the podium: the first one's laps and time,
 * the others' gap; each with the laps and the metre lap once entered (with
 * `metreDigits` digits) instead of the time; in qualifying the best lap. */
export function entryResult(
  entry: PodiumEntry,
  podium: Podium,
  metreDigits: number,
  t: Translate,
): string {
  if (podium.ranking === 'qualifying') return formatLapTime(entry.best_lap_ms);
  const laps = lapsWithMetreLap(entry.laps, entry.metre_lap, metreDigits);
  if (entry !== podium.entries[0]) {
    const gap = gapText(entry, podium, t);
    return entry.metre_lap != null && !entry.disqualified
      ? t('winner.gap_metre_lap', { gap, laps })
      : gap;
  }
  if (entry.metre_lap != null) {
    return t('winner.laps_metre_lap', { laps });
  }
  return entry.time_ms === null
    ? t('winner.laps_only', { count: entry.laps })
    : t('winner.laps_time', { count: entry.laps, time: formatLapTime(entry.time_ms) });
}

/** How far `entry` is behind the winner: laps, metre lap marks or time in a race, the best
 * lap after a qualifying, the time after a consistency race; empty for the winner, `–` when it cannot be
 * told. */
export function gapText(entry: PodiumEntry, podium: Podium, t: Translate): string {
  const leader = podium.entries[0];
  if (entry === leader) return '';
  if (entry.disqualified) return t('winner.disqualified');
  // A consistency race places by the spread: more laps may come after.
  if (podium.ranking === 'consistency') return formatLapTime(entry.time_ms);
  if (podium.ranking === 'qualifying') {
    return entry.best_lap_ms !== null && leader.best_lap_ms !== null
      ? `+${formatLapTime(entry.best_lap_ms - leader.best_lap_ms)}`
      : '–';
  }
  if (entry.laps < leader.laps) return t('gap.laps', { count: leader.laps - entry.laps });
  // On the same laps the metre lap decides first.
  const marks = (leader.metre_lap ?? 0) - (entry.metre_lap ?? 0);
  if (marks > 0) return t('gap.marks', { count: marks });
  return entry.time_ms !== null && leader.time_ms !== null
    ? `+${formatLapTime(entry.time_ms - leader.time_ms)}`
    : '–';
}

/** Whose best lap is the fastest; of equal ones the better classified. */
export function fastestEntry(podium: Podium): PodiumEntry | null {
  let fastest: PodiumEntry | null = null;
  for (const entry of podium.entries) {
    if (entry.best_lap_ms === null) continue;
    if (fastest === null || entry.best_lap_ms < (fastest.best_lap_ms ?? Infinity)) {
      fastest = entry;
    }
  }
  return fastest;
}

/** The average lap of a race entry, in whole ms. */
export function averageLapMs(entry: PodiumEntry): number | null {
  if (entry.time_ms === null || entry.laps === 0) return null;
  return Math.round(entry.time_ms / entry.laps);
}

/** Whether `entry` belongs to the lanes a display chose (`null`: all, so
 * none stands out). The overall result of a race in heats has no lanes: the
 * driver on a chosen lane in the last heat counts. */
export function isOwnEntry(
  entry: PodiumEntry,
  chosen: readonly number[] | null,
  lanes: readonly Lane[],
): boolean {
  if (chosen === null) return false;
  if (entry.lane !== null) return chosen.includes(entry.lane);
  const id = entry.driver?.id;
  return id !== undefined && chosen.some((lane) => lanes[lane]?.driver?.id === id);
}

/** The initials shown in place of a photo: of the first two words. */
export function initials(name: string): string {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0].toUpperCase())
    .join('');
}

/** The ids of the competitors on the lanes a display chose, to find them
 * in a series' table: in a series of `kind` `drivers` the drivers', in one
 * of `teams` the saved teams' (the two count their ids apart, so a team
 * may have a driver's id); none for a display of every lane. */
export function ownCompetitors(
  chosen: readonly number[] | null,
  lanes: readonly Lane[],
  kind: SeriesKind,
): number[] {
  if (chosen === null) return [];
  return chosen.flatMap((lane) => {
    const id = kind === 'teams' ? lanes[lane]?.team?.id : lanes[lane]?.driver?.id;
    return id === undefined || id === null ? [] : [id];
  });
}
