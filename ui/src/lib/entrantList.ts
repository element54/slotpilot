// A list of drivers or teams with their cars that a form holds: the regular
// drivers of a series, who drives on a race day, who is there. It is edited
// with the pieces of the one list in setup (EntrantRow.svelte,
// FieldAdd.svelte), whose commands change the form's list here instead of
// the service's.

import { withPickNames } from './driverNames';
import type { Roster } from './field';
import type { ClientMessage, EntrantInput, FieldEntry } from './protocol';

/** Every driver of an entrant, the one who starts first. */
export function crewOf(entrant: EntrantInput): number[] {
  return [entrant.driver, ...(entrant.co_drivers ?? [])];
}

/** `list` as the pieces of the list in setup show it; whoever was deleted
 * meanwhile is left out. */
export function entriesOf(list: readonly EntrantInput[], roster: Roster): FieldEntry[] {
  const drivers = withPickNames(roster.drivers);
  const driverOf = (id: number) => drivers.find((driver) => driver.id === id);
  return list.flatMap((entrant): FieldEntry[] => {
    const driver = driverOf(entrant.driver);
    if (driver === undefined) return [];
    const team = roster.teams.find((team) => team.id === entrant.team) ?? null;
    const crew = crewOf(entrant).flatMap((id) => driverOf(id) ?? []);
    return [
      {
        driver,
        car: roster.cars.find((car) => car.id === entrant.car) ?? null,
        team,
        drivers: team ? crew : [],
        lane: null,
      },
    ];
  });
}

/** `list` after `message`, one of the commands of the list in setup; who
 * is in it already stays as they are. */
export function changeList(list: EntrantInput[], message: ClientMessage): EntrantInput[] {
  switch (message.type) {
    case 'set_entrants':
      return message.entrants;
    case 'remove_entrant':
      return list.filter((entrant) => entrant.driver !== message.driver);
    case 'add_entrants': {
      const taken = list.flatMap(crewOf);
      const added = message.entrants.filter(
        (entrant) => !crewOf(entrant).some((driver) => taken.includes(driver)),
      );
      return [...list, ...added];
    }
    default:
      return list;
  }
}

/** Those of `list` who are there, as the drivers `absent` are not: a team
 * drives with its others, unless nobody of it is there. */
export function presentOf(list: readonly EntrantInput[], absent: readonly number[]) {
  return list.flatMap((entrant): EntrantInput[] => {
    const [driver, ...co_drivers] = crewOf(entrant).filter((id) => !absent.includes(id));
    if (driver === undefined) return [];
    if (driver === entrant.driver && co_drivers.length === (entrant.co_drivers ?? []).length) {
      return [entrant];
    }
    return [{ ...entrant, driver, co_drivers }];
  });
}

/** `absent` once `drivers` are there or not. */
export function togglePresence(
  absent: readonly number[],
  drivers: readonly number[],
  there: boolean,
): number[] {
  const others = absent.filter((id) => !drivers.includes(id));
  return there ? others : [...absent, ...drivers.filter((id) => !absent.includes(id))];
}
