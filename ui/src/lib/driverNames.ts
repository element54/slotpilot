// How a driver is called where another has the same name. Race views,
// results and tables show the year of birth the service gives with a driver
// (only where drivers of the same run share a name). The lists race control
// picks from tell namesakes apart themselves, from the birth dates only
// race control reads.

import { formatDate } from './format';
import { sameName } from './transfer';

/** A driver (or competitor) as an answer of the service names them. */
interface Named {
  name: string;
  /** Only there if it is to be shown. */
  birth_year?: number | null;
}

/** `name` with the year of birth behind it, if there is one: "Jonas Keller
 * (1987)". */
export function withYear(name: string, year: number | null | undefined): string {
  return year == null ? name : `${name} (${year})`;
}

/** What a view calls `driver`: the name, with the year of birth if the
 * service gives it. Never for announcements: see `spokenDriver`. */
export function shownName(driver: Named): string {
  return withYear(driver.name, driver.birth_year);
}

/** What a view calls `team`: drivers put together for the run by their
 * names with the years they need, a saved team by its own. */
export function shownTeam(
  team: { id?: number | null; name: string },
  drivers: readonly Named[] = [],
): string {
  const joined = (name: (driver: Named) => string) => drivers.map(name).join(' / ');
  // A team of another installation unknown here keeps its own name.
  if (team.id != null || joined((driver) => driver.name) !== team.name) return team.name;
  return joined(shownName);
}

/** A driver of a list to pick from: one race control manages, with the
 * full birth date, or one of a run or a result, with a year at most. */
interface Pickable extends Named {
  id: number;
  short_name: string;
  birth_date?: string | null;
}

/** The language of the page, as `App.svelte` sets it. */
export const pageLanguage = () =>
  (typeof document === 'undefined' ? '' : document.documentElement.lang) || 'en';

/** `drivers` with a `name` that tells each from the others: those of one
 * name get the year of birth behind it, or the short name without a birth
 * date; if that is not enough both, then the full date, at last the id. */
export function withPickNames<T extends Pickable>(
  drivers: readonly T[],
  language: string = pageLanguage(),
): T[] {
  const year = (d: T) => d.birth_date?.slice(0, 4) ?? d.birth_year?.toString() ?? null;
  const both = (first: string | null, d: T) =>
    first === null ? d.short_name : `${first}, ${d.short_name}`;
  const ways: ((d: T) => string)[] = [
    (d) => year(d) ?? d.short_name,
    (d) => both(year(d), d),
    (d) => both(d.birth_date ? formatDate(d.birth_date, language) : year(d), d),
  ];
  return drivers.map((driver) => {
    const namesakes = drivers.filter((other) => sameName(other.name, driver.name));
    if (namesakes.length < 2) return driver;
    const way = ways.find((way) => new Set(namesakes.map(way)).size === namesakes.length);
    const mark = way ? way(driver) : `${ways[2](driver)}, #${driver.id}`;
    return { ...driver, name: `${driver.name} (${mark})` };
  });
}
