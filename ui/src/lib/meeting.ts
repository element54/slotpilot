// A race in heats as race control sets it up and follows it: the list of
// drivers sent to the service, and how the heat plan is shown.

import type { MessageKey, Params } from './i18n';
import type { Entrant, EntrantInput, Heat, Meeting, RaceStatus } from './protocol';

/** The entrants as the service takes them, by id. */
export function entrantInputs(entrants: Entrant[]): EntrantInput[] {
  return entrants.map((entrant) => ({ driver: entrant.driver.id, car: entrant.car?.id ?? null }));
}

/** The list with `entrant` at the end; unchanged if the driver is in it. */
export function addEntrant(list: EntrantInput[], entrant: EntrantInput): EntrantInput[] {
  return list.some((e) => e.driver === entrant.driver) ? list : [...list, entrant];
}

export function removeEntrant(list: EntrantInput[], driver: number): EntrantInput[] {
  return list.filter((entrant) => entrant.driver !== driver);
}

/** The list with the entrant at `index` moved `by` places (negative: up);
 * unchanged if that leaves the list. */
export function moveEntrant(list: EntrantInput[], index: number, by: number): EntrantInput[] {
  const target = index + by;
  if (index < 0 || index >= list.length || target < 0 || target >= list.length) return list;
  const moved = [...list];
  const [entrant] = moved.splice(index, 1);
  moved.splice(target, 0, entrant);
  return moved;
}

export function setCar(list: EntrantInput[], driver: number, car: number | null): EntrantInput[] {
  return list.map((entrant) => (entrant.driver === driver ? { ...entrant, car } : entrant));
}

/** The drivers not in the list yet. */
export function availableDrivers<T extends { id: number }>(
  drivers: T[],
  list: EntrantInput[],
): T[] {
  return drivers.filter((driver) => !list.some((entrant) => entrant.driver === driver.id));
}

/** The title of heat `index`: heats are counted within their round; a
 * final of one heat has no number. */
export function heatTitle(heats: Heat[], index: number): { key: MessageKey; params: Params } {
  const round = heats[index]?.round ?? 'heats';
  const number = heats.slice(0, index + 1).filter((heat) => heat.round === round).length;
  if (round === 'heats') return { key: 'meeting.heat', params: { number } };
  const finals = heats.filter((heat) => heat.round === 'final').length;
  return finals === 1
    ? { key: 'meeting.final', params: {} }
    : { key: 'meeting.final_number', params: { number } };
}

/** The heat the race views name next to the race: the one under way, or
 * the next one between heats; `null` outside a race in heats or when none
 * is due. */
export function heatLabel(
  meeting: Meeting | null,
  state: RaceStatus,
  t: (key: MessageKey, params?: Params) => string,
): string | null {
  const index = meeting?.current_heat ?? null;
  if (meeting === null || index === null) return null;
  if (state !== 'running' && state !== 'paused' && state !== 'between_runs') return null;
  const { key, params } = heatTitle(meeting.heats, index);
  let label = t(key, params);
  if (meeting.heats[index]?.round === 'heats') {
    const total = meeting.heats.filter((heat) => heat.round === 'heats').length;
    label = t('meeting.heat_of', { heat: label, total });
  }
  return state === 'between_runs' ? t('meeting.next', { heat: label }) : label;
}

export type HeatStatus = 'driven' | 'driving' | 'next' | 'planned';

/** Where heat `index` stands while the race is in `state`. */
export function heatStatus(meeting: Meeting, index: number, state: RaceStatus): HeatStatus {
  if (meeting.heats[index]?.driven) return 'driven';
  if (meeting.current_heat !== index) return 'planned';
  return state === 'running' || state === 'paused' ? 'driving' : 'next';
}

/** The entrant who is driver `id`. */
export function entrantOf(meeting: Meeting, id: number): Entrant | undefined {
  return meeting.entrants.find((entrant) => entrant.driver.id === id);
}
