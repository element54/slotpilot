// A race in heats as race control sets it up and follows it: the list of
// drivers sent to the service, and how the heat plan is shown, which a
// qualifying whose drivers take turns shares (`heatsOf`).

import { shownName, shownTeam } from './driverNames';
import type { MessageKey, Params, Translate } from './i18n';
import type {
  Entrant,
  EntrantInput,
  Heat,
  Meeting,
  QualifyingPlan,
  RaceStatus,
  Snapshot,
} from './protocol';

/** Something driven in its turn: a heat of a race, or a run of a
 * qualifying, which is a group or one driver (`name`). */
export type PlannedHeat = Pick<Heat, 'seats' | 'driven'> & {
  round: Heat['round'] | 'group' | 'driver';
  name?: string;
};

/** The heats of a race in heats or the runs of a qualifying, as
 * `Meeting` has them. */
export interface HeatsPlan extends Pick<
  Meeting,
  'entrants' | 'current_heat' | 'shown_heat' | 'bracket'
> {
  heats: PlannedHeat[];
}

/** The runs of a qualifying as heats; `lane` is the one all drive on when
 * they go one after another, `null` for groups. */
function runsAsHeats(plan: QualifyingPlan, lane: number | null): HeatsPlan {
  const { entrants } = plan;
  const nameOf = (driver: number | undefined) => {
    const entrant = entrants.find((entrant) => entrant.driver.id === driver);
    return entrant ? entrantName(entrant) : '–';
  };
  return {
    entrants,
    heats: plan.runs.map(({ seats, driven }) => ({
      seats: seats.map((seat) => ({ ...seat, fuel: null })),
      driven,
      ...(lane === null ? { round: 'group' } : { round: 'driver', name: nameOf(seats[0]?.driver) }),
    })),
    current_heat: plan.current_run,
    shown_heat: plan.shown_run,
  };
}

type Heats = Pick<Snapshot, 'meeting' | 'qualifying'>;

/** What is driven one after the other: the heats of a race in heats, or
 * the runs of a qualifying whose drivers take turns, also before such a
 * race; `null` in any other run. */
export function heatsOf({ meeting, qualifying }: Heats): HeatsPlan | null {
  return qualifying?.plan ? runsAsHeats(qualifying.plan, qualifying.lane) : meeting;
}

/** What drives in turn: heats, the groups of a qualifying or its drivers
 * one after another; `null` if nobody takes turns. */
export type Turns = 'heats' | 'groups' | 'drivers' | null;

export function turnsOf({
  kind,
  meeting,
  qualifying,
}: Partial<Heats & Pick<Snapshot, 'kind'>>): Turns {
  if (kind === 'race') return meeting ? 'heats' : null;
  if (kind !== 'qualifying' || !qualifying?.plan) return null;
  return qualifying.lane === null ? 'groups' : 'drivers';
}

/** What a run has several of, each with an end of its own: as `Turns`, or
 * the drivers of a qualifying one after another who each have a lane of
 * their own (`lanes`), whose runs the snapshot does not list; `null` if it
 * is one, which its end ends. */
export type Parts = NonNullable<Turns> | 'lanes' | null;

export function partsOf(
  snapshot: Pick<Snapshot, 'kind' | 'meeting' | 'qualifying' | 'track'>,
): Parts {
  const turns = turnsOf(snapshot);
  if (snapshot.kind !== 'qualifying') return turns;
  if (turns !== null) return snapshot.qualifying.plan?.runs.length === 1 ? null : turns;
  // Without any driver each lane has its turn.
  const alone = snapshot.track.lanes.filter((lane) => lane.driver).length === 1;
  return (snapshot.qualifying?.lane ?? null) === null || alone ? null : 'lanes';
}

/** The run's state in words, by what drives in turn. */
export function stateText(state: RaceStatus, turns: Turns): MessageKey {
  return state === 'between_runs' && turns === 'groups'
    ? 'status.between_groups'
    : `status.${state}`;
}

/** The state of the run `snapshot` shows, in words. */
export function stateKey(
  snapshot: Pick<Snapshot, 'state'> & Partial<Heats & Pick<Snapshot, 'kind'>>,
): MessageKey {
  return stateText(snapshot.state, turnsOf(snapshot));
}

/** The entrants as the service takes them, by id. */
export function entrantInputs(entrants: Entrant[]): EntrantInput[] {
  return entrants.map((entrant) => {
    const input: EntrantInput = { driver: entrant.driver.id, car: entrant.car?.id ?? null };
    if (!entrant.team) return input;
    return {
      ...input,
      team: entrant.team.id,
      co_drivers: (entrant.drivers ?? []).map((d) => d.id).filter((id) => id !== entrant.driver.id),
    };
  });
}

/** Every driver of an entrant: the one who starts, and a team's others. */
function crewOf(entrant: EntrantInput): number[] {
  return [entrant.driver, ...(entrant.co_drivers ?? [])];
}

/** A saved team as an entrant: its first member starts. */
export function teamEntrant(
  team: { id: number; members: number[] },
  car: number | null,
): EntrantInput | null {
  const [driver, ...co_drivers] = team.members;
  if (driver === undefined) return null;
  return { driver, car, team: team.id, co_drivers };
}

/** What a race in heats calls an entrant: its team, else its driver. */
export function entrantName(entrant: Entrant): string {
  return entrant.team ? shownTeam(entrant.team, entrant.drivers) : shownName(entrant.driver);
}

/** The saved teams that can still enter: with members, none of them in
 * the list yet. */
export function availableTeams<T extends { members: number[] }>(
  teams: T[],
  list: EntrantInput[],
): T[] {
  const taken = list.flatMap(crewOf);
  return teams.filter(
    (team) => team.members.length > 0 && !team.members.some((id) => taken.includes(id)),
  );
}

/** The list with another car for the entrant `driver` starts for. */
export function setCar(list: EntrantInput[], driver: number, car: number | null): EntrantInput[] {
  return list.map((entrant) => (entrant.driver === driver ? { ...entrant, car } : entrant));
}

/** The drivers not in the list yet. */
export function availableDrivers<T extends { id: number }>(
  drivers: T[],
  list: EntrantInput[],
): T[] {
  const taken = list.flatMap(crewOf);
  return drivers.filter((driver) => !taken.includes(driver.id));
}

/** The heading of the plan of what drives in turn. */
export function planTitle(turns: Turns): MessageKey {
  if (turns === 'groups') return 'qualifying.groups';
  return turns === 'drivers' ? 'qualifying.order' : 'meeting.plan';
}

/** The ids of `entrants` in their order, with two drivers in each other's
 * place. */
export function swapped(entrants: readonly Entrant[], one: number, other: number): number[] {
  return entrants.map(({ driver: { id } }) => (id === one ? other : id === other ? one : id));
}

/** The title of heat `index`: heats are counted within their round (the
 * runs of a tournament bracket as heats); a final of one heat has no
 * number. In a qualifying the group's number or the driver's name. */
export function heatTitle(
  heats: readonly PlannedHeat[],
  index: number,
): { key: MessageKey; params: Params } {
  const round = heats[index]?.round ?? 'heats';
  if (round === 'driver') {
    return { key: 'qualifying.driver', params: { name: heats[index].name ?? '–' } };
  }
  if (round === 'group') return { key: 'qualifying.group', params: { number: index + 1 } };
  const number = heats.slice(0, index + 1).filter((heat) => heat.round === round).length;
  if (round !== 'final') return { key: 'meeting.heat', params: { number } };
  const finals = heats.filter((heat) => heat.round === 'final').length;
  return finals === 1
    ? { key: 'meeting.final', params: {} }
    : { key: 'meeting.final_number', params: { number } };
}

/** The title of heat `index` with how many its round has: "Heat 2 of 6",
 * "Group 2 of 3". A final and a driver have only their own title. */
export function heatOf(heats: readonly PlannedHeat[], index: number, t: Translate): string {
  const { key, params } = heatTitle(heats, index);
  const label = t(key, params);
  const round = heats[index]?.round;
  if (round !== 'heats' && round !== 'group') return label;
  const total = heats.filter((heat) => heat.round === round).length;
  return t('meeting.heat_of', { heat: label, total });
}

/** The heat the race views name next to the race: the one under way, or
 * the next one between heats; `null` where nobody takes turns or when none
 * is due. */
export function heatLabel(
  meeting: HeatsPlan | null,
  state: RaceStatus,
  t: (key: MessageKey, params?: Params) => string,
): string | null {
  const index = meeting?.current_heat ?? null;
  if (meeting === null || index === null) return null;
  if (state !== 'running' && state !== 'paused' && state !== 'between_runs') return null;
  const label = heatOf(meeting.heats, index, t);
  return state === 'between_runs' ? t('meeting.next', { heat: label }) : label;
}

type HeatStatus = 'driven' | 'driving' | 'next' | 'planned';

/** Where heat `index` stands while the race is in `state`. */
export function heatStatus(meeting: HeatsPlan, index: number, state: RaceStatus): HeatStatus {
  if (meeting.heats[index]?.driven) return 'driven';
  if (meeting.current_heat !== index) return 'planned';
  // The time up, it is not over before its metre laps are in.
  const driving = state === 'running' || state === 'paused' || state === 'metre_laps';
  return driving ? 'driving' : 'next';
}

/** The heat driven now or next, which the service names once the race in
 * heats has begun (`current_heat`); in setup it is the first of the plan.
 * `null` when none is due. */
export function nextHeat(
  meeting: Pick<HeatsPlan, 'current_heat' | 'heats'>,
  state: RaceStatus,
): number | null {
  if (meeting.current_heat !== null) return meeting.current_heat;
  return state === 'setup' && meeting.heats.length > 0 ? 0 : null;
}

/** Where race control's page shows the heat plan outside setup, which has
 * a layout of its own: between heats, as the next one is what matters then,
 * above the standings of the heat just driven, else below them. The start
 * lights count as under way, so that it moves only once a heat. */
export function heatPlanPlace(state: RaceStatus, countingDown: boolean): 'above' | 'below' {
  return state === 'between_runs' && !countingDown ? 'above' : 'below';
}

/** The entrant who is driver `id`. */
export function entrantOf(meeting: Pick<Meeting, 'entrants'>, id: number): Entrant | undefined {
  return meeting.entrants.find((entrant) => entrant.driver.id === id);
}

/** The heat on show in a race in heats, or the run on show in a qualifying
 * whose drivers take turns, whose drivers the lanes and the standings name
 * and which penalties and corrections call their heat; `null` in any other
 * run or in setup. */
export function shownHeat({ meeting, qualifying }: Heats): number | null {
  return meeting?.shown_heat ?? qualifying?.plan?.shown_run ?? null;
}

/** The heat or run of them under way or next. */
export function currentHeat({ meeting, qualifying }: Heats): number | null {
  return meeting?.current_heat ?? qualifying?.plan?.current_run ?? null;
}
