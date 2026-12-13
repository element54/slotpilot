// Penalties as race control and the race views show them: what a penalty
// takes, which kinds a run allows, and what a standings row carries.

import type { ResultKind, ResultPenaltyKind } from './api';
import type { MessageKey, Params } from './i18n';
import type { Penalty, PenaltyEntry, SessionKind, Standing } from './protocol';
import type { PenaltyFile, RaceFile } from './profiles';

type T = (key: MessageKey, params?: Params) => string;

export type PenaltyKind = Penalty['kind'];

/** Seconds as people write them: no trailing zeros. */
function seconds(ms: number): number {
  return Math.round(ms / 100) / 10;
}

/** What `penalty` takes, in words; also for speech. */
export function penaltyText(penalty: Penalty, t: T): string {
  switch (penalty.kind) {
    case 'time':
      return t('penalty.time', { count: seconds(penalty.time_ms) });
    case 'laps':
      return t('penalty.laps', { count: penalty.laps });
    case 'stop_and_go':
      return t('penalty.stop_and_go');
    case 'disqualified':
      return t('penalty.disqualified');
  }
}

/** What a penalty of a saved result takes, in words. */
export function resultPenaltyText(penalty: ResultPenaltyKind, t: T): string {
  return penaltyText(penalty.kind === 'stop_and_go' ? { kind: penalty.kind } : penalty, t);
}

/** The kinds race control may give in a run of `kind`: none in practice,
 * in qualifying only laps (best laps struck) and disqualification. */
export function penaltyKindsFor(kind: SessionKind): PenaltyKind[] {
  switch (kind) {
    case 'practice':
      return [];
    case 'qualifying':
      return ['laps', 'disqualified'];
    case 'race':
    case 'mini':
      return ['time', 'laps', 'stop_and_go', 'disqualified'];
  }
}

/** The penalty of `kind` with `value` (seconds or laps, ignored for the
 * others); `null` if it would take nothing. */
export function penaltyFromInput(kind: PenaltyKind, value: number): Penalty | null {
  switch (kind) {
    case 'time':
      return Number.isFinite(value) && value > 0
        ? { kind: 'time', time_ms: Math.round(value * 1000) }
        : null;
    case 'laps':
      return Number.isInteger(value) && value > 0 ? { kind: 'laps', laps: value } : null;
    case 'stop_and_go':
    case 'disqualified':
      return { kind };
  }
}

/** Short labels for what penalties do to a standings row beyond penalty
 * time (shown on its own): disqualification alone, else laps taken off
 * and a stop-and-go still to serve. */
export function penaltyBadges(
  row: Pick<Standing, 'laps_deducted' | 'disqualified' | 'stop_and_go'>,
  t: T,
): string[] {
  if (row.disqualified) return [t('penalty.badge.disqualified')];
  const badges: string[] = [];
  if (row.laps_deducted > 0) badges.push(t('penalty.badge.laps', { count: row.laps_deducted }));
  const due = row.stop_and_go;
  if (due !== null) {
    badges.push(
      due.stand_ms !== null
        ? t('penalty.badge.standing', {
            seconds: Math.floor(due.stand_ms / 1000),
          })
        : due.laps_left === 0
          ? t('penalty.badge.due_now')
          : t('penalty.badge.due', { count: due.laps_left }),
    );
  }
  return badges;
}

/** The penalties of `heat` (`null` outside a race in heats), newest
 * first. */
export function penaltiesOfHeat(penalties: PenaltyEntry[], heat: number | null): PenaltyEntry[] {
  return penalties.filter((p) => p.heat === heat).sort((a, b) => b.id - a.id);
}

/** The kinds race control may give in a saved result of `kind`: as in
 * the run, and in the overall result of a race in heats only
 * disqualification (time and laps go on its heats). */
export function resultPenaltyKinds(kind: ResultKind): PenaltyKind[] {
  switch (kind) {
    case 'practice':
      return [];
    case 'qualifying':
      return penaltyKindsFor('qualifying');
    case 'meeting':
      return ['disqualified'];
    default:
      return penaltyKindsFor('race');
  }
}

/** A penalty for a saved result; a stop-and-go given after the run is
 * replaced at once by `replacementS` seconds (as typed; sent in whole
 * milliseconds). `null` if it takes nothing. */
export function resultPenaltyFromInput(
  kind: PenaltyKind,
  value: number,
  replacementS: number,
): ResultPenaltyKind | null {
  const penalty = kind === 'stop_and_go' ? { kind } : penaltyFromInput(kind, value);
  return penalty === null ? null : resultPenaltyOf(penalty, replacementS);
}

/** A stop-and-go's replacement of `seconds` (as typed) in whole
 * milliseconds; `null` unless above 0, as the race profile's
 * `replacement_s` and the result schema's `replacement_ms` require (one
 * not served would otherwise cost nothing). */
export function replacementMs(seconds: number): number | null {
  if (!Number.isFinite(seconds)) return null;
  const ms = Math.round(seconds * 1000);
  return ms >= 1 ? ms : null;
}

/** `penalty` for a saved result: a stop-and-go can no longer be served
 * and is replaced at once by `replacementS` seconds; `null` for a
 * replacement that is not above 0 (see `replacementMs`). */
export function resultPenaltyOf(penalty: Penalty, replacementS: number): ResultPenaltyKind | null {
  switch (penalty.kind) {
    case 'time':
    case 'laps':
      return penalty;
    case 'stop_and_go': {
      const replacement_ms = replacementMs(replacementS);
      return replacement_ms === null ? null : { kind: 'stop_and_go', replacement_ms };
    }
    case 'disqualified':
      return { kind: 'disqualified' };
  }
}

/** A penalty of a race profile file in the units of the run. */
function penaltyOfFile(penalty: PenaltyFile): Penalty {
  return penalty.kind === 'time'
    ? { kind: 'time', time_ms: Math.round(penalty.time_s * 1000) }
    : penalty;
}

/** The named penalties of a race profile file, as race control picks them. */
export function catalogOf(file: RaceFile): { name: string; penalty: Penalty }[] {
  return (file.penalties?.catalog ?? []).map((named) => ({
    name: named.name,
    penalty: penaltyOfFile(named.penalty),
  }));
}

/** The seconds a stop-and-go not served adds, as the race profile says. */
export function replacementOf(file: RaceFile): number {
  return file.penalties?.stop_and_go?.replacement_s ?? 20;
}
