// Pit stops as the race views and race control show them: how many a
// driver made and, in races with required stops, how many are still open.

import type { MessageKey, Params } from './i18n';
import type { Standing } from './protocol';

type T = (key: MessageKey, params?: Params) => string;

/** A short text for a driver's pit stops, e.g. `2× pit` or `1× pit, 1
 * required open`; `null` while there is nothing to tell. */
export function pitBadge(row: Pick<Standing, 'pit_stops' | 'pit_stops_open'>, t: T): string | null {
  const open = row.pit_stops_open;
  if (open !== null && open > 0) {
    return t('pits.badge_open', { count: row.pit_stops, open });
  }
  if (row.pit_stops === 0) return null;
  return t(open === 0 ? 'pits.badge_done' : 'pits.badge', { count: row.pit_stops });
}

/** What still to tell about the stops required, for a card: `null` without
 * such a rule. */
export function pitOpenHint(row: Pick<Standing, 'pit_stops_open'>, t: T): string | null {
  const open = row.pit_stops_open;
  if (open === null) return null;
  return open > 0 ? t('pits.open', { count: open }) : t('pits.done');
}
