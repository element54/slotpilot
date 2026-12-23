// The start gaps race control sees before a pursuit race (in the lanes'
// rows of setup, `LaneSetup.svelte`), from the snapshot's `pursuit_preview`, which the
// service works out exactly as the start will.

import { formatLapTime } from './format';
import type { Translate } from './i18n';
import type { PursuitGap, Snapshot } from './protocol';

/** The start gap of lane `lane` in the pursuit race about to start; `null`
 * when there is nothing to show: no pursuit race next, no driver on the
 * lane, or no qualifying time at all, when the notice says everyone starts
 * together. */
export function pursuitGap(
  snapshot: Pick<Snapshot, 'pursuit_preview' | 'pursuit_without_qualifying'>,
  lane: number,
): PursuitGap | null {
  if (snapshot.pursuit_without_qualifying) return null;
  return snapshot.pursuit_preview?.find((gap) => gap.lane === lane) ?? null;
}

/** A start gap as the standings write a gap, `+4.200`; the lanes that
 * start with the first green in words. */
export function startGapText(gapMs: number, t: Translate): string {
  return gapMs === 0 ? t('pursuit.first_green') : `+${formatLapTime(gapMs)}`;
}

/** A driver's best lap of the last qualifying, or that they have none. */
export function qualifyingBestText(bestMs: number | null | undefined, t: Translate): string {
  return bestMs === null || bestMs === undefined ? t('pursuit.no_time') : formatLapTime(bestMs);
}
