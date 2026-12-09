// Logic of the winner screen: once a race or a qualifying is over, every
// race view shows its final classification. Up to three drivers stand on a
// podium; with more, the winner gets a large card beside the list of all.

import { formatLapTime } from '../format';
import type { MessageKey, Params } from '../i18n';
import type { Lane, Podium, PodiumEntry } from '../protocol';

type Translate = (key: MessageKey, params?: Params) => string;

/** The most drivers the podium shows; with more, the list. */
export const PODIUM_PLACES = 3;

export type PodiumLayout = 'podium' | 'list';

/** How the winner screen shows `podium`. */
export function podiumLayout(podium: Podium): PodiumLayout {
  return podium.entries.length <= PODIUM_PLACES ? 'podium' : 'list';
}

/** A place on the podium: `step` 1 is the highest. */
export interface PodiumStep {
  entry: PodiumEntry;
  step: 1 | 2 | 3;
}

/** The podium from left to right: second, first, third, as far as there
 * are drivers. */
export function podiumSteps(podium: Podium): PodiumStep[] {
  const [first, second, third] = podium.entries;
  const steps: PodiumStep[] = [];
  if (second) steps.push({ entry: second, step: 2 });
  if (first) steps.push({ entry: first, step: 1 });
  if (third) steps.push({ entry: third, step: 3 });
  return steps;
}

/** How far `entry` is behind the winner: laps or time in a race, the best
 * lap after a qualifying; empty for the winner, `–` when it cannot be
 * told. */
export function gapText(entry: PodiumEntry, podium: Podium, t: Translate): string {
  const leader = podium.entries[0];
  if (entry === leader) return '';
  if (entry.disqualified) return t('winner.disqualified');
  if (podium.ranking === 'qualifying') {
    return entry.best_lap_ms !== null && leader.best_lap_ms !== null
      ? `+${formatLapTime(entry.best_lap_ms - leader.best_lap_ms)}`
      : '–';
  }
  if (entry.laps < leader.laps) return t('gap.laps', { count: leader.laps - entry.laps });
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
