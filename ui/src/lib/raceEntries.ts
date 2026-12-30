// The penalties and corrections of the run on show as race control's list
// beside the standings has them (RaceEntries.svelte).

import { correctionsOfHeat, correctionText, revocableCorrections } from './corrections';
import type { Translate } from './i18n';
import { shownHeat } from './meeting';
import { penaltiesOfHeat, penaltyText } from './penalties';
import type { ClientMessage, Snapshot } from './protocol';

export interface RaceEntry {
  kind: 'penalty' | 'correction';
  id: number;
  who: string;
  what: string;
  /** When it was given, by whom and where it stands. */
  meta: string;
  /** Taken back: struck through. */
  struck: boolean;
  /** The message that takes it back; `null` when it cannot be. */
  revoke: ClientMessage | null;
}

/** The entries of the run on show, of the heat (or run of a qualifying) on
 * show (`shownHeat`): first the penalties, then the corrections, each newest first. The service
 * does not say which of a penalty and a correction came first. */
export function raceEntries(
  snapshot: Pick<Snapshot, 'penalties' | 'corrections' | 'meeting' | 'qualifying'>,
  may: { penalties: boolean; corrections: boolean },
  name: (row: number) => string,
  t: Translate,
): RaceEntry[] {
  const heat = shownHeat(snapshot);
  const inHeat = heat === null ? {} : { heat };
  const penalties = may.penalties ? penaltiesOfHeat(snapshot.penalties, heat) : [];
  const corrections = may.corrections ? correctionsOfHeat(snapshot.corrections, heat) : [];
  const revocable = revocableCorrections(corrections);
  return [
    ...penalties.map((entry): RaceEntry => ({
      kind: 'penalty',
      id: entry.id,
      who: name(entry.lane),
      what: penaltyText(entry.penalty, t) + (entry.name ? ` · ${entry.name}` : ''),
      meta: [
        t('penalties.lap', { lap: entry.lap }),
        ...(entry.source === 'race_control' ? [] : [t(`penalties.source.${entry.source}`)]),
        ...(entry.status === 'active' ? [] : [t(`penalties.status.${entry.status}`)]),
      ].join(' · '),
      struck: entry.status === 'revoked',
      revoke:
        entry.status === 'revoked' ? null : { type: 'revoke_penalty', id: entry.id, ...inHeat },
    })),
    ...corrections.map((entry): RaceEntry => ({
      kind: 'correction',
      id: entry.id,
      who: name(entry.lane),
      what: correctionText(entry.correction, t),
      meta: entry.revoked ? t('corrections.revoked') : '',
      struck: entry.revoked,
      revoke:
        !entry.revoked && revocable.has(entry.id)
          ? { type: 'revoke_correction', id: entry.id, ...inHeat }
          : null,
    })),
  ];
}
