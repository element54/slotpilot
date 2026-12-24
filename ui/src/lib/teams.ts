// Teams: drivers who share a car on a lane and take turns. Race control
// puts a saved team or several drivers on a lane in setup and hands the car
// to another driver during a run; results name the team and the driver of
// each lap.

import { shownName, shownTeam } from './driverNames';
import type { Driver, ResultDriver, ResultEntry, ResultSummary, Team } from './api';
import { formatCountdown } from './format';
import type { MessageKey, Params, Translate } from './i18n';
import type { Lane, Standing } from './protocol';

/** Who drives on a lane, as `assign_lane` sends it. */
export interface Assignment {
  /** The driver who starts. */
  driver: number | null;
  car: number | null;
  /** The saved team, if any. */
  team: number | null;
  /** The other drivers, in the order offered for a change. */
  co_drivers: number[];
}

/** The lane's assignment as the snapshot shows it in setup. */
export function assignmentOf(lane: Lane): Assignment {
  const driver = lane.driver?.id ?? null;
  return {
    driver,
    car: lane.car?.id ?? null,
    team: lane.team?.id ?? null,
    co_drivers: lane.drivers.map((d) => d.id).filter((id) => id !== driver),
  };
}

/** What the lane's first choice shows: a saved team, a driver (also one
 * starting for drivers put together on the lane), or nobody. */
export function choiceOf(assignment: Assignment): string {
  if (assignment.team !== null) return `team:${assignment.team}`;
  if (assignment.driver !== null) return `driver:${assignment.driver}`;
  return '';
}

/** The assignment after choosing `value` in the lane's first choice; the
 * car stays. A team brings its drivers in their order. */
export function choose(assignment: Assignment, value: string, teams: Team[]): Assignment {
  const car = assignment.car;
  const [kind, id] = value.split(':');
  if (kind === 'team') {
    const team = teams.find((t) => t.id === Number(id));
    const [first = null, ...rest] = team?.members ?? [];
    return { driver: first, car, team: team?.id ?? null, co_drivers: rest };
  }
  if (kind === 'driver') {
    return { driver: Number(id), car, team: null, co_drivers: [] };
  }
  return { driver: null, car, team: null, co_drivers: [] };
}

/** The assignment with the starting driver's own car (the one a guest
 * brought when signing up, `preferred_car`) put on a lane that has none
 * yet, if that car still exists; else as it was. A car chosen stays. */
export function withPreferredCar(
  assignment: Assignment,
  drivers: readonly Pick<Driver, 'id' | 'preferred_car'>[],
  cars: readonly { id: number }[],
): Assignment {
  if (assignment.car !== null || assignment.driver === null) return assignment;
  const preferred = drivers.find((d) => d.id === assignment.driver)?.preferred_car ?? null;
  if (preferred === null || !cars.some((car) => car.id === preferred)) return assignment;
  return { ...assignment, car: preferred };
}

/** Every driver of the lane, the one who starts first. */
export function crewOf(assignment: Assignment): number[] {
  return assignment.driver === null
    ? [...assignment.co_drivers]
    : [assignment.driver, ...assignment.co_drivers];
}

/** The assignment with `driver` added as the last of the lane's drivers;
 * the first one starts. */
export function addDriver(assignment: Assignment, driver: number): Assignment {
  if (crewOf(assignment).includes(driver)) return assignment;
  if (assignment.driver === null) return { ...assignment, driver };
  return { ...assignment, co_drivers: [...assignment.co_drivers, driver] };
}

/** The assignment without `driver`; if they started, the next one does. */
export function removeDriver(assignment: Assignment, driver: number): Assignment {
  const [first = null, ...rest] = crewOf(assignment).filter((id) => id !== driver);
  return { ...assignment, driver: first, co_drivers: rest };
}

/** The assignment with `driver` starting; the others keep their order. */
export function startWith(assignment: Assignment, driver: number): Assignment {
  const crew = crewOf(assignment);
  if (!crew.includes(driver)) return assignment;
  return { ...assignment, driver, co_drivers: crew.filter((id) => id !== driver) };
}

/** Whether a team drives on the lane. */
export function isTeam(assignment: Assignment): boolean {
  return assignment.team !== null || assignment.co_drivers.length > 0;
}

/** How long until a planned change, as said: whole minutes as minutes,
 * else seconds. */
export function changeIn(seconds: number, t: (key: MessageKey, params?: Params) => string): string {
  if (seconds === 60) return t('announce.in_one_minute');
  if (seconds > 60 && seconds % 60 === 0) {
    return t('announce.in_minutes', { minutes: seconds / 60 });
  }
  return t('announce.in_seconds', { seconds });
}

/** The planned driver change of a standing as a badge: when and who; `null`
 * if none. */
export function changeBadge(
  standing: Pick<Standing, 'next_change'>,
  t: (key: MessageKey, params?: Params) => string,
): string | null {
  const next = standing.next_change;
  if (!next) return null;
  if (next.in_ms <= 0) return t('race.change_due', { name: shownName(next.driver) });
  return t('race.next_change', { time: formatCountdown(next.in_ms), name: shownName(next.driver) });
}

/** What a result calls an entry: its team, else its driver. */
export function entryName(entry: ResultEntry): string | null {
  if (entry.team) return shownTeam(entry.team, entry.drivers);
  return entry.driver ? shownName(entry.driver) : null;
}

/** What a result calls an entry in a table: its team, else its driver,
 * else that the driver is unknown. */
export function entryLabel(entry: ResultEntry, t: Translate): string {
  return entryName(entry) ?? t('driver.unknown');
}

/** What a result calls an entry where lanes tell the entries apart: its
 * team, else its driver, else `lane`. A result brought by a data import
 * (`imported`) says that the driver is unknown instead: somebody drove,
 * the lane does not stand for them. */
export function entryOrLane(
  entry: ResultEntry,
  lane: string,
  imported: boolean,
  t: Translate,
): string {
  return entryName(entry) ?? (imported || entry.lane === null ? t('driver.unknown') : lane);
}

/** Who won the run of a results list as shown: also that the driver is
 * unknown; empty for a run without entries. */
export function winnerLabel(
  row: Pick<ResultSummary, 'winner' | 'winner_team' | 'entries'>,
  t: Translate,
): string {
  return winnerName(row) ?? (row.entries > 0 ? t('driver.unknown') : '');
}

/** Who won the run of a results list: the driver, else the team, whose
 * drivers another race program did not know. */
export function winnerName(row: Pick<ResultSummary, 'winner' | 'winner_team'>): string | null {
  return row.winner ? shownName(row.winner) : (row.winner_team ?? null);
}

/** Every team driver of a result's entries, to name the driver an event
 * is about. */
export function teamDrivers(entries: readonly ResultEntry[]): ResultDriver[] {
  return entries.flatMap((entry) => entry.drivers ?? []);
}

/** The drivers of a team entry with how many laps each completed, in the
 * order offered; empty for a single driver. */
export function lapsPerDriver(entry: ResultEntry): { driver: ResultDriver; laps: number }[] {
  return (entry.drivers ?? []).map((driver) => ({
    driver,
    laps: (entry.lap_drivers ?? []).filter((id) => id === driver.id).length,
  }));
}

/** The name of driver `id` among `drivers`; `–` if not there. */
export function driverName(
  drivers: readonly { id: number; name: string; birth_year?: number }[],
  id: number,
): string {
  const found = drivers.find((driver) => driver.id === id);
  return found ? shownName(found) : '–';
}
