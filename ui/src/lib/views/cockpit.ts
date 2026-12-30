// The driver cockpit: one panel per lane with only that driver's values, a
// huge last lap and its difference to the best before it, the recent laps,
// the tank and the car ahead.

import { stateKey } from '../meeting';
import { formatLapTime } from '../format';
import type { MessageKey } from '../i18n';
import {
  isRace,
  type Fuel,
  type Gap,
  type KnockoutState,
  type Mode,
  type Refuel,
  type SessionKind,
  type Snapshot,
  type Standing,
} from '../protocol';
import { gapBetween } from './standings';

/** A lap this much slower than the personal best stands out, e.g. a
 * refuelling stop or a crash. */
export const SLOW_LAP_FACTOR = 1.15;

export interface CockpitLap {
  /** Counted from 1. */
  lap: number;
  ms: number;
  /** `fastest`: the fastest lap of all lanes; `personal`: this driver's
   * best; `slow`: far slower than the personal best; `off-pace`: it
   * counts, but its time does not. */
  mark: 'fastest' | 'personal' | 'slow' | 'off-pace' | null;
}

/** The recent laps of `standing`, oldest first, numbered by the laps timed
 * (`timed_laps`: a lap penalty or laps added by hand shift no number);
 * `fastestMs` is the fastest lap of all lanes. */
export function recentLaps(standing: Standing, fastestMs: number | null): CockpitLap[] {
  const first = standing.timed_laps - standing.recent_laps_ms.length + 1;
  const best = standing.best_lap_ms;
  return standing.recent_laps_ms.map((ms, index) => ({
    lap: first + index,
    ms,
    mark: standing.laps_off_pace?.includes(first + index)
      ? 'off-pace'
      : ms === best
        ? ms === fastestMs
          ? 'fastest'
          : 'personal'
        : best !== null && ms > best * SLOW_LAP_FACTOR
          ? 'slow'
          : null,
  }));
}

/** How much slower (positive) or faster (negative) the last lap was than
 * the best before it; `null` before the second lap. */
export function lapDelta(standing: Standing): number | null {
  if (standing.last_lap_ms === null || standing.previous_best_lap_ms === null) return null;
  return standing.last_lap_ms - standing.previous_best_lap_ms;
}

/** A lap delta with its sign: `+0.086`, `−0.061`. */
export function formatDelta(ms: number): string {
  const sign = ms > 0 ? '+' : ms < 0 ? '−' : '±';
  return sign + formatLapTime(Math.abs(ms));
}

/** The car one place ahead of `lane` and the gap to it; `null` for the
 * leader. `standings` are in the order of the race. */
export function carAhead(
  standings: Standing[],
  lane: number,
): { lane: number; gap: Gap | null } | null {
  const index = standings.findIndex((standing) => standing.lane === lane);
  if (index <= 0) return null;
  const ahead = standings[index - 1];
  return { lane: ahead.lane, gap: gapBetween(ahead, standings[index]) };
}

/** The laps a driver has to drive, if there is a number: a lap race, or a
 * qualifying run over laps; never a knock-out race (`knockout`), nor the
 * replay of a result that does not say how long the run was (0 laps). */
export function lapTarget(
  kind: SessionKind,
  mode: Mode,
  qualifying: Mode,
  knockout?: KnockoutState,
): number | null {
  if (knockout !== undefined) return null;
  const target = isRace(kind) ? mode : kind === 'qualifying' ? qualifying : null;
  return target?.kind === 'laps' && target.laps > 0 ? target.laps : null;
}

const LOW_HINTS: Record<Refuel, MessageKey> = {
  start_finish: 'cockpit.fuel_low',
  sensor: 'cockpit.fuel_low_sensor',
  zone: 'cockpit.fuel_low_zone',
  none: 'cockpit.fuel_laps',
};

const EMPTY_HINTS: Record<Refuel, MessageKey> = {
  start_finish: 'cockpit.fuel_empty',
  sensor: 'cockpit.fuel_empty_sensor',
  zone: 'cockpit.fuel_empty_zone',
  none: 'cockpit.fuel_empty_none',
};

/** What the cockpit says below the tank: when low or empty, where to
 * refuel (`refuel`), unless the lane does not. */
export function fuelHint(
  fuel: Fuel,
  refuel: Refuel = 'start_finish',
): { key: MessageKey; params: { count?: number } } {
  if (fuel.refuelling) return { key: 'cockpit.fuel_refuelling', params: {} };
  if (fuel.empty) return { key: EMPTY_HINTS[refuel], params: {} };
  return {
    key: fuel.low ? LOW_HINTS[refuel] : 'cockpit.fuel_laps',
    params: { count: fuel.laps_left },
  };
}

/** The drafts a cockpit panel is drawn on, in its design pixels: wide,
 * the last lap beside the cards, and tall, the cards below it. */
export const COCKPIT_WIDE = { width: 1224, height: 744 } as const;
export const COCKPIT_TALL = { width: 680, height: 1000 } as const;

/** How much larger a grid with more columns must draw its panels to be
 * taken instead: of two about as good, the one with fewer columns. */
const MORE_COLUMNS = 1.05;

/** How the panels of `lanes` share a field `width` × `height` with `gap`
 * between them (a 16:9 screen before it is measured): the columns and
 * rows, and whether the panels are tall. Of the grids without a whole
 * column empty, the one whose panels come out largest, each in the shape
 * that suits its cell best: three lanes side by side on a wide screen, one
 * below the other on an upright one. */
export function cockpitGrid(
  lanes: number,
  width = 1600,
  height = 900,
  gap = 18,
): { columns: number; rows: number; tall: boolean } {
  const count = Math.max(1, lanes);
  if (width <= 0 || height <= 0) return cockpitGrid(count);
  let best = { columns: 1, rows: count, tall: false };
  let bestScale = 0;
  for (let columns = 1; columns <= count; columns++) {
    const rows = Math.ceil(count / columns);
    if ((columns - 1) * rows >= count) continue;
    const cellWidth = (width - gap * (columns - 1)) / columns;
    const cellHeight = (height - gap * (rows - 1)) / rows;
    const scale = (draft: { width: number; height: number }) =>
      Math.min(cellWidth / draft.width, cellHeight / draft.height);
    const tall = scale(COCKPIT_TALL) > scale(COCKPIT_WIDE);
    const size = Math.max(scale(COCKPIT_TALL), scale(COCKPIT_WIDE));
    if (bestScale === 0 || size > bestScale * MORE_COLUMNS) {
      best = { columns, rows, tall };
      bestScale = size;
    }
  }
  return best;
}

/** The height the cockpit's panels are arranged for, of the `height` they
 * have now: with the room of what comes and goes, so that they keep their
 * places in a pause or a shower and only shrink. `weather` is the height of
 * the weather above them (0: none), which stands `gap` away; `over` what the
 * view leaves free for the lamps, the notices, race control's buttons and
 * the bar of a replay. */
export function cockpitFieldHeight(
  height: number,
  gap: number,
  { weather, over }: { weather: number; over: number },
): number {
  return height + (weather > 0 ? weather + gap : 0) + over;
}

/** What the cockpits show of the track: where the controller switches the
 * track power, whether it is on (`key`) with the race's state below
 * (`detail`); otherwise only the state, `powered` while it runs. */
export function trackState(
  snapshot: Pick<Snapshot, 'state' | 'track_power'> &
    Partial<Pick<Snapshot, 'kind' | 'meeting' | 'qualifying'>> & {
      track: { power_relays: boolean };
    },
): { powered: boolean; key: MessageKey; detail: MessageKey | null } {
  const state = stateKey(snapshot);
  if (!snapshot.track.power_relays) {
    return { powered: snapshot.state === 'running', key: state, detail: null };
  }
  return {
    powered: snapshot.track_power,
    key: snapshot.track_power ? 'power.on' : 'power.off',
    detail: state,
  };
}
