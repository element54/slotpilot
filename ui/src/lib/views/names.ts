// How the race views and the screens at the end write a driver's name: the
// last name smaller below the first (views/DriverName.svelte). Where two
// lines are not legible the first name stands alone, with as much of the
// last name as tells apart drivers of the run with the same first name:
// "Max M.".

import { shownTeam } from '../driverNames';
import { laneLabel } from '../lanes';
import { heatsOf } from '../meeting';
import type { Translate } from '../i18n';
import type { DriverRef, Entrant, PodiumEntry, Snapshot } from '../protocol';
import { entryName } from './podium';

/** A name as DriverName shows it. */
export interface ViewName {
  /** The large line. */
  first: string;
  /** The smaller line below; `null` without one. */
  last: string | null;
  /** What stands there alone where the smaller line has no room. */
  alone: string;
  /** The year of birth behind the last of these lines, never cut; only
   * where another driver of the run has the same name. */
  year?: number;
}

type Named = Pick<DriverRef, 'id' | 'first_name' | 'last_name' | 'birth_year'>;

/** A name in one piece, as of a team or a lane. */
export function oneLine(text: string): ViewName {
  return { first: text, last: null, alone: text };
}

/** Every driver of the run: on the lanes, entered in a race in heats or a
 * qualifying by turns, and the others of their teams. */
export function runDrivers(
  snapshot: Pick<Snapshot, 'track' | 'meeting' | 'qualifying'>,
): DriverRef[] {
  const entries = [...snapshot.track.lanes, ...(heatsOf(snapshot)?.entrants ?? [])];
  return entries.flatMap(({ driver, drivers }) => [
    ...(driver ? [driver] : []),
    ...(drivers ?? []),
  ]);
}

const key = (text: string) => text.toLocaleLowerCase();

/** The first name, followed by the start of the last name if another of
 * `drivers` has the same first name: as many letters as no other of them
 * starts with. One of the very same name is told apart by the year of
 * birth, not by letters. */
function aloneName(driver: Named, drivers: readonly Named[]): string {
  const { first_name: first, last_name: last } = driver;
  if (!last) return first;
  const namesakes = drivers.filter(
    (other) =>
      other.id !== driver.id &&
      key(other.first_name) === key(first) &&
      key(other.last_name ?? '') !== key(last),
  );
  if (namesakes.length === 0) return first;
  const others = namesakes.map((other) => key(other.last_name ?? ''));
  const letters = [...last];
  let count = 1;
  const start = () => letters.slice(0, count).join('');
  while (count < letters.length && others.some((other) => other.startsWith(key(start())))) count++;
  // A dot in place of a single letter saves nothing.
  return count + 1 >= letters.length ? `${first} ${last}` : `${first} ${start().trim()}.`;
}

/** The name of `driver` among the `drivers` of the run. */
export function driverViewName(driver: Named, drivers: readonly Named[]): ViewName {
  return {
    first: driver.first_name,
    last: driver.last_name,
    alone: aloneName(driver, drivers),
    ...(driver.birth_year == null ? {} : { year: driver.birth_year }),
  };
}

/** The name on lane `index`: its driver's, else the lane's. */
export function laneViewName(
  snapshot: Pick<Snapshot, 'track' | 'meeting' | 'qualifying'>,
  index: number,
  t: Translate,
): ViewName {
  const driver = snapshot.track.lanes[index]?.driver;
  if (!driver) return oneLine(laneLabel(snapshot.track.lanes, index, t));
  return driverViewName(driver, runDrivers(snapshot));
}

/** Whether a driver on one of `lanes` has a last name: then cards side by
 * side keep its line for everyone, so that they line up. */
export function anyLastName(snapshot: Pick<Snapshot, 'track'>, lanes: readonly number[]): boolean {
  return lanes.some((lane) => Boolean(snapshot.track.lanes[lane]?.driver?.last_name));
}

/** The name of an entrant of a race in heats: the team's, else the
 * driver's. */
export function entrantViewName(entrant: Entrant, drivers: readonly Named[]): ViewName {
  return entrant.team
    ? oneLine(shownTeam(entrant.team, entrant.drivers))
    : driverViewName(entrant.driver, drivers);
}

/** The name of a classified `entry`: the team's, else the driver's, else
 * the lane's. */
export function entryViewName(
  entry: PodiumEntry,
  drivers: readonly Named[],
  t: Translate,
): ViewName {
  if (entry.team) return oneLine(entry.team);
  if (entry.driver) return driverViewName(entry.driver, drivers);
  return oneLine(entryName(entry, t));
}

/** The last name's size as a share of the first name's. */
export const LAST_SHARE = 0.62;
/** The smallest last name that can be read, in CSS pixels. */
const LAST_LEAST = 11.5;
/** How far a line shrinks before it is cut. */
const LINE_LEAST = 0.55;
/** A name in one piece shrinks this far; longer, it takes two lines of
 * `WRAPPED`. */
const PIECE_LEAST = 0.75;
const WRAPPED = 0.62;

/** Whether the last name shows below the first in a font of `size` CSS
 * pixels, where the view has room for `lines` lines. */
export function showsLast(size: number, lines: number): boolean {
  return lines >= 2 && size * LAST_SHARE >= LAST_LEAST;
}

/** Whether a name in one piece on one line would be cut even at its least
 * size: it is written on two then, however small they are. */
export function pieceCut(natural: number, room: number): boolean {
  return natural * LINE_LEAST > room;
}

/** How large a line `natural` wide is written in `room`, as a share of its
 * size; `wrap`: on two lines. `piece`: the whole name, with room for two
 * lines; `least`: the smallest share, below which it is cut. */
export function lineFit(
  natural: number,
  room: number,
  piece = false,
  least = LINE_LEAST,
): { share: number; wrap: boolean } {
  if (natural <= 0 || room <= 0 || natural <= room) return { share: 1, wrap: false };
  // A hair less, so that rounding cuts nothing.
  const share = (0.995 * room) / natural;
  if (piece && share < PIECE_LEAST) return { share: WRAPPED, wrap: true };
  return { share: Math.max(least, share), wrap: false };
}
