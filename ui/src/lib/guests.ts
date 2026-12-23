// Guests: drivers entered by name in race control's setup, or signed up by
// QR code. They count like every driver; lists to pick from show them in a
// group of their own, and the drivers page makes them regular drivers or
// deletes them.

import { ApiError, type Api, type Driver, type DriverInput } from './api';
import type { ComboOption } from './combo';
import { pageLanguage } from './driverNames';
import { formatDate } from './format';
import type { Translate } from './i18n';
import { letters, suggestShortName } from './lanes';
import { limits } from './limits';
import { idEntries } from './pick';
import { sameName } from './transfer';

/** The drivers to pick from: the regular ones, then the guests, each under
 * a heading. */
export function driverEntries(
  drivers: readonly { id: number; name: string; guest: boolean }[],
  t: Translate,
  prefix = '',
): ComboOption[] {
  const group = (guest: boolean, heading: string) =>
    idEntries(
      drivers.filter((driver) => driver.guest === guest),
      { prefix, group: heading },
    );
  return [...group(false, t('roster.drivers')), ...group(true, t('guest.group'))];
}

/** `name` on one line as a first and a last name: the last of several
 * words is the last name. Matches `DriverName::split` in slotpilot-store. */
export function splitName(name: string): { first_name: string; last_name: string | null } {
  const words = name.trim().split(/\s+/);
  const last = words.length > 1 ? (words.pop() ?? null) : null;
  return { first_name: words.join(' '), last_name: last };
}

/** The guest that text typed into a field stands for, or `null` if it is
 * blank or what the list calls a driver to tell them from another
 * ("Jonas Keller (1987)"), which is nobody's name. `picked` are `drivers`
 * as the list names them. */
export function typedGuest(
  text: string,
  drivers: readonly { name: string }[],
  picked: readonly { name: string }[],
): string | null {
  const name = text.trim().replace(/\s+/g, ' ');
  if (name === '') return null;
  const listed = (list: readonly { name: string }[]) => list.some((d) => sameName(d.name, name));
  return listed(picked) && !listed(drivers) ? null : name;
}

/** A short name for a guest: the one a driver's form suggests, filled up
 * with X where the name has too few letters; if another driver has it, one
 * made of other letters of the name or with a digit, as far as there is
 * one nobody has. */
export function guestShortName(name: string, taken: readonly string[]): string {
  const length = limits.short_name_chars;
  const all = letters(name);
  const last = letters(name.trim().split(/\s+/).at(-1) ?? '');
  const filled = (source: string[]) => source.slice(0, length).join('').padEnd(length, 'X');
  const usual = suggestShortName(name) ?? filled(all);
  const others: string[] = [];
  // Anna Berg: ABE, then BEG, BRG …
  if (last.length < all.length) others.push(filled([...all.slice(0, 1), ...last]));
  const source = last.length >= length ? last : all;
  for (let second = 1; second < source.length; second++) {
    for (let third = second + 1; third < source.length; third++) {
      others.push(filled([source[0], source[second], source[third]]));
    }
  }
  const stem = [...usual].slice(0, length - 1).join('');
  for (let digit = 2; digit <= 9; digit++) others.push(`${stem}${digit}`);
  const free = (short: string) => !taken.includes(short);
  return [usual, ...others].find(free) ?? usual;
}

/** What race control decided about a name that a driver has already. */
export type NamesakeAnswer =
  | { driver: number }
  /** Somebody else: a new guest, with a birth date if given. */
  | { birth_date: string | null };

/** A driver of the name typed, as the question shows them. */
export interface Namesake {
  id: number;
  name: string;
  /** What tells them from others of the name. */
  detail: string;
  /** Already on the lane or in the race. */
  taken: boolean;
}

/** The drivers of the name `name`, to choose from. */
export function namesakesOf(
  name: string,
  drivers: readonly Driver[],
  taken: readonly number[],
  t: Translate,
  language: string = pageLanguage(),
): Namesake[] {
  return drivers
    .filter((driver) => sameName(driver.name, name))
    .map((driver) => ({
      id: driver.id,
      name: `${driver.name} (${driver.short_name})`,
      detail: [
        driver.birth_date === null
          ? t('clash.without_birth_date')
          : t('clash.born', { date: formatDate(driver.birth_date, language) }),
        ...(driver.guest ? [t('guest.mark')] : []),
        ...(taken.includes(driver.id) ? [t('guest.taken')] : []),
      ].join(' · '),
      taken: taken.includes(driver.id),
    }));
}

/** The driver that `name`, typed into a field, stands for: a new guest, or
 * who race control says it is (`ask`) if drivers have the name. The
 * drivers are read anew, for one entered elsewhere meanwhile. `null` if
 * race control thought better of it; `drivers` has the driver in it. */
export async function enterGuest(
  name: string,
  api: Pick<Api, 'drivers' | 'createDriver'>,
  ask: (drivers: Driver[]) => Promise<NamesakeAnswer | null>,
): Promise<{ driver: Driver; drivers: Driver[] } | null> {
  const drivers = await api.drivers();
  let birthDate: string | null = null;
  if (drivers.some((driver) => sameName(driver.name, name))) {
    const answer = await ask(drivers);
    if (answer === null) return null;
    if ('driver' in answer) {
      const driver = drivers.find((driver) => driver.id === answer.driver);
      return driver ? { driver, drivers } : null;
    }
    birthDate = answer.birth_date;
  }
  const driver = await api.createDriver({
    ...splitName(name),
    short_name: guestShortName(
      name,
      drivers.map((driver) => driver.short_name),
    ),
    spoken_name: null,
    birth_date: birthDate,
    guest: true,
  });
  return { driver, drivers: [...drivers, driver] };
}

/** `driver` as they are, but a regular driver. */
export function asRegular(driver: Driver): DriverInput {
  return {
    first_name: driver.first_name,
    last_name: driver.last_name,
    short_name: driver.short_name,
    spoken_name: driver.spoken_name,
    birth_date: driver.birth_date,
    guest: false,
  };
}

/** Which drivers the drivers page shows. */
export type DriverFilter = 'all' | 'regular' | 'guests';
export const driverFilters: DriverFilter[] = ['all', 'regular', 'guests'];

export function filterDrivers<T extends { guest: boolean }>(
  drivers: readonly T[],
  filter: DriverFilter,
): T[] {
  return drivers.filter((driver) => filter === 'all' || driver.guest === (filter === 'guests'));
}

/** How deleting several drivers went: how many are gone, who is still
 * there, and why the first of these is. */
interface Deleted {
  gone: number;
  left: string[];
  reason: unknown;
}

/** Deletes `drivers` one after the other; one that cannot be deleted does
 * not keep the others. One deleted elsewhere meanwhile is gone too. */
export async function deleteEach(
  drivers: readonly { id: number; name: string }[],
  remove: (id: number) => Promise<unknown>,
): Promise<Deleted> {
  const result: Deleted = { gone: 0, left: [], reason: null };
  for (const driver of drivers) {
    try {
      await remove(driver.id);
      result.gone += 1;
    } catch (problem) {
      if (problem instanceof ApiError && problem.code === 'unknown_driver') {
        result.gone += 1;
        continue;
      }
      if (result.left.length === 0) result.reason = problem;
      result.left.push(driver.name);
    }
  }
  return result;
}

/** How many names a question lists before it only counts the rest. */
const NAMES_LISTED = 10;

/** `names` in a row, the first few of many. */
export function nameList(names: readonly string[], t: Translate): string {
  const listed = names.slice(0, NAMES_LISTED).join(', ');
  const more = names.length - NAMES_LISTED;
  return more > 0 ? t('guest.and_more', { names: listed, count: more }) : listed;
}
