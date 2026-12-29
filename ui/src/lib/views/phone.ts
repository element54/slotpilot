// The phone view: a driver follows their own lanes, sees when to refuel and
// may call chaos. Race control, logged in on the phone, also pauses and
// resumes.

import type { Role } from '../api';
import { can } from '../permissions';
import type { MessageKey, Translate } from '../i18n';
import type { DeviceStatus, RaceStatus, Refuel, Snapshot } from '../protocol';
import { blockedBy } from '../raceControl';
import { formatLanes, parseLanes } from './route';
import type { ViewRow } from './standings';

/** Where the phone keeps its lane choice. */
export const PHONE_LANES_KEY = 'phone.lanes';

/** The lanes to show: those of the link (`fixed`), else the choice the
 * phone remembers (`null` lanes: all); `null` if the driver has to choose. */
export function phoneLanes(
  link: number[] | null,
  remembered: string | null,
): { lanes: number[] | null; fixed: boolean } | null {
  if (link !== null) return { lanes: link, fixed: true };
  if (remembered === 'all') return { lanes: null, fixed: false };
  const lanes = parseLanes(remembered);
  return lanes === null ? null : { lanes, fixed: false };
}

/** Whether the driver may choose other lanes: not those of the link. */
export function lanesChangeable(choice: { fixed: boolean } | null): boolean {
  return choice !== null && !choice.fixed;
}

/** The lanes ticked when the choice opens: those chosen before that the
 * track has (`laneCount`); `null`: all. */
export function lanesToPick(
  choice: { lanes: number[] | null } | null,
  laneCount: number,
): number[] | null {
  if (choice === null) return [];
  return choice.lanes === null ? null : choice.lanes.filter((lane) => lane < laneCount);
}

/** A lane choice as the phone remembers it. */
export function rememberedLanes(lanes: number[] | null): string {
  return lanes === null ? 'all' : formatLanes(lanes);
}

/** The lanes whose tank is low or empty and that are not refuelling. */
export function fuelWarnings(rows: ViewRow[]): { lane: number; empty: boolean }[] {
  return rows
    .filter((row) => row.fuel !== null && (row.fuel.low || row.fuel.empty) && !row.fuel.refuelling)
    .map((row) => ({ lane: row.lane, empty: row.fuel!.empty }));
}

const LOW_WARNINGS: Record<Refuel, MessageKey> = {
  start_finish: 'phone.fuel_low',
  sensor: 'phone.fuel_low_sensor',
  zone: 'phone.fuel_low_zone',
  none: 'phone.fuel_low_none',
};

const EMPTY_WARNINGS: Record<Refuel, MessageKey> = {
  start_finish: 'phone.fuel_empty',
  sensor: 'phone.fuel_empty_sensor',
  zone: 'phone.fuel_empty_zone',
  none: 'phone.fuel_empty_none',
};

/** The text of a fuel warning: where to refuel (`refuel`), unless the
 * lane does not. */
export function fuelWarningKey(
  warning: { lane: number; empty: boolean },
  refuel: Refuel,
): MessageKey {
  return (warning.empty ? EMPTY_WARNINGS : LOW_WARNINGS)[refuel];
}

/** The buttons of the phone: chaos while something runs, for everyone;
 * pause or resume for race control. None during a replay (`replay`),
 * whose state is not the race's. */
export function phoneButtons(
  state: RaceStatus,
  role: Role | null,
  countingDown = false,
  replay = false,
): { chaos: boolean; toggle: 'pause' | 'resume' | null } {
  if (replay) return { chaos: false, toggle: null };
  const control = can(role, 'control_race');
  // While the start lights count down, a pause calls the start off.
  const running = state === 'running' || countingDown;
  return {
    chaos: running && can(role, 'call_chaos'),
    toggle: !control ? null : running ? 'pause' : state === 'paused' ? 'resume' : null,
  };
}

/** Why the phone's pause or resume (`toggle`) is held back now, as race
 * control's notices say (a resume while a device is missing or a chaos
 * switch is on); `null` when it is not, or there is no such button. */
export function toggleHeldBy(
  toggle: 'pause' | 'resume' | null,
  snapshot: Pick<Snapshot, 'kind' | 'state' | 'track' | 'chaos_switches' | 'drivers_without_lane'>,
  devices: readonly DeviceStatus[],
  t: Translate,
): string | null {
  return toggle === null ? null : blockedBy(toggle, snapshot, devices, t);
}
