// The field: the one list of drivers and teams for every kind of run, as
// race control fills it in setup. The service keeps it (`Status.field`) and
// changes it by the commands made here.

import type { Car, Driver, Team } from './api';
import { nameList } from './guests';
import type { Translate } from './i18n';
import { availableDrivers, entrantInputs, entrantName, teamEntrant, turnsOf } from './meeting';
import type { ClientMessage, EntrantInput, FieldEntry, Snapshot } from './protocol';
import { choose, withPreferredCar, type Assignment } from './teams';

/** What race control chooses from. */
export interface Roster {
  drivers: Driver[];
  teams: Team[];
  cars: Car[];
}

/** Those without a lane, in the order in which they get one. */
export function waitingOf(field: readonly FieldEntry[]): FieldEntry[] {
  return field.filter((entry) => entry.lane === null);
}

/** Those who wait for a lane in the run `snapshot` shows: none where
 * everyone drives in turn, in heats, groups or one by one. */
export function waitingForLane(
  snapshot: Pick<Snapshot, 'kind' | 'meeting' | 'qualifying'>,
  field: readonly FieldEntry[],
): FieldEntry[] {
  return turnsOf(snapshot) === null ? waitingOf(field) : [];
}

/** The first of `lanes` lanes nobody is on; `null` if there is none. */
export function freeLane(field: readonly FieldEntry[], lanes: number): number | null {
  const free = Array.from({ length: lanes }, (_, lane) => lane).find(
    (lane) => !field.some((entry) => entry.lane === lane),
  );
  return free ?? null;
}

/** What a pick box calls an entry of the field that waits. */
export const WAITING = 'waiting:';

/** The entry of the field that a pick box's value stands for: one waiting,
 * a saved team, or a driver on their own (one in a team is picked out of
 * it instead). */
function entryOf(field: readonly FieldEntry[], value: string): FieldEntry | undefined {
  const [kind, id] = value.split(':');
  return field.find((entry) => {
    if (kind === 'team') return entry.team?.id === Number(id);
    if (entry.driver.id !== Number(id)) return false;
    return kind === 'waiting' || (kind === 'driver' && !entry.team);
  });
}

/** What picking `value` on `lane` does: who is in the field already changes
 * places with the driver there, each keeping their car; anyone else comes
 * in and takes the lane's car over, or brings their own. */
export function pickOnLane(
  lane: number,
  now: Assignment,
  value: string,
  field: readonly FieldEntry[],
  { drivers, teams, cars }: Roster,
): ClientMessage {
  const entry = entryOf(field, value);
  if (entry) return { type: 'place_entrant', driver: entry.driver.id, lane };
  const next = withPreferredCar(choose(now, value, teams), drivers, cars);
  return { type: 'assign_lane', lane, ...next };
}

/** The entry that picking `value` ("driver:3", "team:2") adds to the
 * field, with the car the driver brought; `null` for none. */
export function entrantFor(value: string, { drivers, teams, cars }: Roster): EntrantInput | null {
  const [kind, id] = value.split(':');
  if (kind === 'team') {
    const team = teams.find((team) => team.id === Number(id));
    return team ? teamEntrant(team, null) : null;
  }
  return kind === 'driver' ? single(Number(id), drivers, cars) : null;
}

function single(driver: number, drivers: readonly Driver[], cars: readonly Car[]): EntrantInput {
  const alone = { driver, car: null, team: null, co_drivers: [] };
  return { driver, car: withPreferredCar(alone, drivers, cars).car };
}

/** The club's drivers who are not in the field yet, without guests. */
export function wholeClub(field: readonly FieldEntry[], { drivers, cars }: Roster): EntrantInput[] {
  const regular = drivers.filter((driver) => !driver.guest);
  return availableDrivers(regular, entrantInputs([...field])).map(({ id }) =>
    single(id, drivers, cars),
  );
}

/** Why the next run does not start while drivers have no lane, and what
 * helps; `null` when nobody is left out. */
export function leftOutNotice(
  snapshot: Pick<Snapshot, 'kind' | 'drivers_without_lane'>,
  t: Translate,
): string | null {
  const names = (snapshot.drivers_without_lane ?? []).map(entrantName);
  if (names.length === 0) return null;
  const key = snapshot.kind === 'race' ? 'field.left_out_race' : 'field.left_out';
  return t(key, { names: nameList(names, t) });
}
