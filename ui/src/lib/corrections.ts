// Corrections of a lane's laps as race control makes and reads them: what
// a correction does, the one entered, and which may be taken back.

import { limits } from './limits';
import type { ResultCorrection, ResultKind } from './api';
import { formatLapTime } from './format';
import type { MessageKey, Params } from './i18n';
import type { Correction, CorrectionEntry } from './protocol';

type T = (key: MessageKey, params?: Params) => string;

export type CorrectionKind = Correction['kind'];

/** The kinds race control chooses from, in their order. */
export const CORRECTION_KINDS: readonly CorrectionKind[] = [
  'split_lap',
  'remove_lap',
  'set_lap_time',
  'adjust_laps',
];

/** What `correction` does, in words; also one of a saved result, which
 * has the same shape. */
export function correctionText(correction: Correction, t: T): string {
  switch (correction.kind) {
    case 'split_lap':
    case 'remove_lap':
      return t(`correction.${correction.kind}`, { lap: correction.lap });
    case 'set_lap_time':
      return t('correction.set_lap_time', {
        lap: correction.lap,
        time: formatLapTime(correction.time_ms),
      });
    case 'adjust_laps':
      return correction.laps > 0
        ? t('correction.laps_added', { count: correction.laps })
        : t('correction.laps_taken_off', { count: -correction.laps });
  }
}

/** The most laps added or taken off at once, as the service takes. */
export const MAX_LAP_ADJUSTMENT = limits.lap_adjustment;

/** What is wrong with adding `laps` (taking off, if negative); `null` if
 * nothing to point out. */
export function lapAdjustmentProblem(laps: number): MessageKey | null {
  return Math.abs(laps) > MAX_LAP_ADJUSTMENT ? 'corrections.too_many_laps' : null;
}

/** The correction of `kind` for lap `lap` (from 1) with `value` (seconds
 * of the lap, or laps to add or, if negative, take off); `null` if it is
 * not one. */
export function correctionFromInput(
  kind: CorrectionKind,
  lap: number,
  value: number,
): Correction | null {
  const validLap = Number.isInteger(lap) && lap >= 1;
  switch (kind) {
    case 'split_lap':
    case 'remove_lap':
      return validLap ? { kind, lap } : null;
    case 'set_lap_time':
      return validLap && Number.isFinite(value) && value > 0
        ? { kind, lap, time_ms: Math.round(value * 1000) }
        : null;
    case 'adjust_laps':
      return Number.isInteger(value) && value !== 0 && lapAdjustmentProblem(value) === null
        ? { kind, laps: value }
        : null;
  }
}

/** The corrections of `heat` (`null` outside a race in heats), newest
 * first. */
export function correctionsOfHeat(
  corrections: CorrectionEntry[],
  heat: number | null,
): CorrectionEntry[] {
  return corrections.filter((c) => c.heat === heat).sort((a, b) => b.id - a.id);
}

/** The ids of the corrections that may be taken back: of each lane, the
 * latest still in force. */
export function revocableCorrections(corrections: CorrectionEntry[]): Set<number> {
  const latest = new Map<number, number>();
  for (const c of corrections) {
    if (!c.revoked && (latest.get(c.lane) ?? -1) < c.id) latest.set(c.lane, c.id);
  }
  return new Set(latest.values());
}

/** Whether a saved result of `kind` takes corrections: not practice nor
 * the overall result of a race in heats (its heats do). */
export function resultCorrectable(kind: ResultKind): boolean {
  return kind === 'race' || kind === 'heat' || kind === 'qualifying';
}

/** The ids of the corrections of a saved result that may be taken back:
 * of each entry, the latest still in force. */
export function revocableResultCorrections(corrections: ResultCorrection[]): Set<number> {
  const latest = new Map<string, number>();
  for (const c of corrections) {
    const key = `${c.lane}/${c.driver?.id ?? ''}`;
    if (!c.revoked && (latest.get(key) ?? -1) < c.id) latest.set(key, c.id);
  }
  return new Set(latest.values());
}
