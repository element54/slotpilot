// The start gaps race control sees before a pursuit race (`PursuitPreview`
// on the race page), from the snapshot's `pursuit_preview`, which the
// service works out exactly as the start will.

import { formatLapTime } from './format';
import type { Translate } from './i18n';
import type { PursuitGap, Snapshot } from './protocol';

/** The start gaps of the pursuit race about to start, in the order the
 * lanes start (by gap, then lane); empty when there is nothing to show: no
 * pursuit race next, or no qualifying time at all, when the notice says
 * everyone starts together. */
export function pursuitPreview(
  snapshot: Pick<Snapshot, 'pursuit_preview' | 'pursuit_without_qualifying'>,
): PursuitGap[] {
  if (snapshot.pursuit_without_qualifying) return [];
  return [...(snapshot.pursuit_preview ?? [])].sort(
    (a, b) => a.gap_ms - b.gap_ms || a.lane - b.lane,
  );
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
