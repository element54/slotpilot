// Who drives next, for the screens a start is given from while nothing
// runs: the plan of a race day in setup (EveningScreen.svelte) and the
// bracket between its duels (BracketScreen.svelte). Whatever the kind of
// run: those on the lanes, the first group or heat, or one driver alone;
// in a race with what they start by, in a practice with who waits.

import type { Translate } from '../i18n';
import { entrantOf, heatOf, heatTitle, heatsOf, nextHeat, turnsOf } from '../meeting';
import {
  isRace,
  type DriverRef,
  type Entrant,
  type FieldEntry,
  type Lane,
  type Snapshot,
} from '../protocol';
import { pursuitGap, startGapText } from '../pursuit';
import { entrantViewName, runDrivers, type ViewName } from './names';

/** A lane and who drives on it next. */
export interface NextSeat {
  /** The track lane, counting from 0. */
  lane: number;
  /** The driver or their team; `null`: the lane is free. */
  name: ViewName | null;
  car: string | null;
  /** In a race where the driver starts, in words: the place in the start
   * order, or in a pursuit race the gap. */
  start: string | null;
}

export interface NextDrivers {
  /** Which group or heat it is, or why nobody is named. */
  title: string | null;
  /** In lane order. */
  seats: NextSeat[];
  /** The group after it, or the next few of those driving alone. */
  later: { title: string; seats: NextSeat[] } | null;
  /** In a practice those without a lane, in the order they get one. */
  waiting: ViewName[];
  /** Of a race what the start order goes by; `null` in any other run. */
  order: string | null;
}

/** How many of those driving one after another are named after the first. */
const ALONE_LATER = 3;

type Shown = Pick<
  Snapshot,
  | 'kind'
  | 'state'
  | 'track'
  | 'meeting'
  | 'qualifying'
  | 'pursuit_preview'
  | 'pursuit_without_qualifying'
>;

/** The driver or team on a lane; `undefined`: nobody. */
function onLane({ driver, drivers, team, car }: Lane): Entrant | undefined {
  return driver ? { driver, drivers, team, car } : undefined;
}

function seatOf(
  lane: number,
  entrant: Entrant | undefined,
  drivers: readonly DriverRef[],
  start: string | null = null,
): NextSeat {
  return {
    lane,
    name: entrant ? entrantViewName(entrant, drivers) : null,
    car: entrant?.car?.name ?? null,
    start,
  };
}

/** Who drives at the next start of `snapshot`, in setup or between two
 * runs; `field` is the status's list of drivers. */
export function nextDrivers(
  snapshot: Shown,
  field: readonly FieldEntry[],
  t: Translate,
): NextDrivers {
  return turnsOf(snapshot) === null ? onLanes(snapshot, field, t) : inTurn(snapshot, t);
}

/** Of heats, or of a qualifying whose drivers take turns. */
function inTurn(snapshot: Shown, t: Translate): NextDrivers {
  const plan = heatsOf(snapshot)!;
  const turns = turnsOf(snapshot);
  const { meeting } = snapshot;
  const drivers = runDrivers(snapshot);
  const next = nextHeat(plan, snapshot.state);
  const seats = (index: number) =>
    (plan.heats[index]?.seats ?? [])
      .map(({ lane, driver }) => {
        const place = plan.entrants.findIndex((entrant) => entrant.driver.id === driver) + 1;
        const start = turns === 'heats' && place > 0 ? t('evening.start_place', { place }) : null;
        return seatOf(lane, entrantOf(plan, driver), drivers, start);
      })
      .sort((a, b) => a.lane - b.lane);
  const nobody = { title: null, seats: [], later: null, waiting: [], order: null };
  if (plan.entrants.length === 0) return { ...nobody, title: t('meeting.no_entrants') };
  if (next === null) return nobody;
  if (turns === 'drivers') {
    const alone = plan.heats.map((_, index) => seats(index)).slice(next);
    return { ...nobody, ...oneAtATime(alone.flat(), next, plan.heats.length, t) };
  }
  const title = heatOf(plan.heats, next, t);
  if (turns === 'groups') {
    const after = heatTitle(plan.heats, next + 1);
    const later = plan.heats[next + 1]
      ? { title: t(after.key, after.params), seats: seats(next + 1) }
      : null;
    return { ...nobody, title, seats: seats(next), later };
  }
  const order =
    meeting!.order === 'qualifying' && !meeting!.qualifying_result
      ? t('meeting.no_qualifying')
      : orderText(t(`meeting.order.${meeting!.order}`), t);
  return { ...nobody, title, seats: seats(next), order };
}

/** Of a run of those on the lanes; one where nobody has a lane may be
 * started all the same, and each is free then. */
function onLanes(snapshot: Shown, field: readonly FieldEntry[], t: Translate): NextDrivers {
  const { kind, qualifying } = snapshot;
  const { lanes } = snapshot.track;
  const without = kind === 'practice' ? field.filter((entry) => entry.lane === null) : [];
  const drivers = [
    ...runDrivers(snapshot),
    ...without.flatMap(({ driver, drivers }) => [driver, ...drivers]),
  ];
  const gaps = lanes.map((_, lane) => pursuitGap(snapshot, lane));
  const all = lanes.map((lane, index) => {
    const gap = gaps[index];
    return seatOf(index, onLane(lane), drivers, gap && startGapText(gap.gap_ms, t));
  });
  const driven = all.some((seat) => seat.name) ? all.filter((seat) => seat.name) : all;
  const nothing = { title: null, later: null, waiting: [], order: null };
  if (kind === 'qualifying' && qualifying.lane !== null) {
    const lane = qualifying.lane;
    const alone = driven.map((seat) => ({ ...seat, lane }));
    return { ...nothing, ...oneAtATime(alone, 0, alone.length, t) };
  }
  const by = gaps.some((gap) => gap !== null)
    ? t('meeting.order.qualifying')
    : t('evening.start_together');
  return {
    ...nothing,
    seats: driven,
    waiting: without.map((entrant) => entrantViewName(entrant, drivers)),
    order: isRace(kind) ? orderText(by, t) : null,
  };
}

/** Those who drive alone, from the next one on: that one large. */
function oneAtATime(
  seats: NextSeat[],
  driven: number,
  total: number,
  t: Translate,
): Pick<NextDrivers, 'title' | 'seats' | 'later'> {
  const after = seats.slice(1, 1 + ALONE_LATER);
  return {
    title: t('evening.one_at_a_time', { number: driven + 1, total }),
    seats: seats.slice(0, 1),
    later: after.length > 0 ? { title: t('evening.then'), seats: after } : null,
  };
}

function orderText(by: string, t: Translate): string {
  return `${t('meeting.order')}: ${by}`;
}

/** The `rows` steps of a race day's plan a screen has room for: all, or
 * those around the one next, else (every one driven) the last. */
export function planShown<T extends { next: boolean }>(steps: readonly T[], rows: number): T[] {
  const next = steps.findIndex((step) => step.next);
  const last = Math.max(0, steps.length - rows);
  const from = next < 0 ? last : Math.min(last, Math.max(0, next - 1));
  return steps.slice(from, from + rows);
}
