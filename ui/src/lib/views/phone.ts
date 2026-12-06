// The phone view: a driver follows their own lanes, sees when to refuel and
// may call chaos. Race control, logged in on the phone, also pauses and
// resumes.

import type { Role } from '../api'
import { can } from '../permissions'
import type { RaceStatus } from '../protocol'
import { formatLanes, parseLanes } from './route'
import type { ViewRow } from './standings'

/** Where the phone keeps its lane choice. */
export const PHONE_LANES_KEY = 'phone.lanes'

/** The lanes to show: those of the link (`fixed`), else the choice the
 * phone remembers (`null` lanes: all); `null` if the driver has to choose. */
export function phoneLanes(
  link: number[] | null,
  remembered: string | null,
): { lanes: number[] | null; fixed: boolean } | null {
  if (link !== null) return { lanes: link, fixed: true }
  if (remembered === 'all') return { lanes: null, fixed: false }
  const lanes = parseLanes(remembered)
  return lanes === null ? null : { lanes, fixed: false }
}

/** A lane choice as the phone remembers it. */
export function rememberedLanes(lanes: number[] | null): string {
  return lanes === null ? 'all' : formatLanes(lanes)
}

/** The lanes whose tank is low or empty and that are not refuelling. */
export function fuelWarnings(rows: ViewRow[]): { lane: number; empty: boolean }[] {
  return rows
    .filter((row) => row.fuel !== null && (row.fuel.low || row.fuel.empty) && !row.fuel.refuelling)
    .map((row) => ({ lane: row.lane, empty: row.fuel!.empty }))
}

/** The buttons of the phone: chaos while something runs, for everyone;
 * pause or resume for race control. */
export function phoneButtons(
  state: RaceStatus,
  role: Role | null,
  countingDown = false,
): { chaos: boolean; toggle: 'pause' | 'resume' | null } {
  const control = can(role, 'control_race')
  // While the start lights count down, a pause calls the start off.
  const running = state === 'running' || countingDown
  return {
    chaos: running && can(role, 'call_chaos'),
    toggle: !control ? null : running ? 'pause' : state === 'paused' ? 'resume' : null,
  }
}
