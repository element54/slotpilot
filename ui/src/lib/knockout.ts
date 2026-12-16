// Knock-out races as race control, the race views and the results show
// them: who is in danger or out, and how long until the next knock-out.

import { formatClock, formatRaceClock } from './format';
import type { Translate } from './i18n';
import type { KnockedOut, KnockoutState } from './protocol';

/** The mark a race view puts over a driver, in the place of the finish
 * mark: finished, warned to go out at the end of the section, or out. */
export type RaceMark = 'finished' | 'danger' | 'out';

/** The mark of `row`; `null` while there is none. A driver out is never
 * finished, and one finished is never in danger. */
export function raceMark(row: {
  finished: boolean;
  knocked_out?: KnockedOut | null;
  in_danger?: boolean;
}): RaceMark | null {
  if (row.knocked_out) return 'out';
  if (row.finished) return 'finished';
  if (row.in_danger) return 'danger';
  return null;
}

/** Where a knock-out race stands, e.g. `Section 2 · next knock-out in 3
 * laps`; `null` in any other run. */
export function knockoutStatus(knockout: KnockoutState | undefined, t: Translate): string | null {
  if (knockout === undefined) return null;
  const section = knockout.section;
  if (knockout.laps_left !== null) {
    return t('knockout.status_laps', { section, count: knockout.laps_left });
  }
  return t('knockout.status_time', {
    section,
    time: formatClock(knockout.in_ms ?? 0, 'up'),
  });
}

/** When an entry of a saved result went out: `lap 3 · 02:21.4`; empty for
 * one that did not. */
export function knockedOutText(
  out: { lap: number; at_s: number } | null | undefined,
  t: Translate,
): string {
  if (!out) return '';
  return t('knockout.out_at', {
    lap: out.lap,
    time: formatRaceClock(Math.round(out.at_s * 1_000)),
  });
}
