// The analog chronograph: per lane a stopwatch whose hand runs with the
// lap under way, a grey hand at the last lap, the best lap marked on the
// rim, and small dials for the lap count and the tank.
//
// The snapshot holds the laps, not when the lap under way began, so the
// view times it itself from the snapshot in which a new lap showed up. The
// hand is for watching only; every time written down comes from the track
// controller.

import { pad } from '../format';
import type { Snapshot } from '../protocol';

/** Round times one turn of the dial may take, in seconds. */
const TURNS_S = [5, 10, 15, 20, 30, 60, 120, 300, 600];
/** One turn reaches at least this far above the fastest lap. */
const ABOVE = 1.25;
/** Steps round the dial. */
export const DIAL_STEPS = 10;
/** Laps per turn of the lap counter without a number of laps to drive. */
const LAPS_PER_TURN = 50;

/** How many seconds one turn of the stopwatch takes: a round time well
 * above the fastest lap, so that the hand turns once per lap. */
export function dialSeconds(fastestMs: number | null): number {
  if (fastestMs === null) return 10;
  const needed = (fastestMs * ABOVE) / 1_000;
  return TURNS_S.find((turn) => turn >= needed) ?? TURNS_S[TURNS_S.length - 1];
}

/** The seconds written round the dial, from twelve o'clock. */
export function dialLabels(turnS: number): string[] {
  return Array.from({ length: DIAL_STEPS }, (_, index) =>
    String(Number(((index * turnS) / DIAL_STEPS).toFixed(2))),
  );
}

/** The angle of a hand showing `ms`, round once per `turnS` seconds; at
 * twelve o'clock without a time. */
export function secondsAngle(ms: number | null, turnS: number): number {
  if (ms === null) return 0;
  return (((ms / 1_000) % turnS) / turnS) * 360;
}

/** The angle of the lap counter's hand: once round for the laps to drive,
 * else once every 50 laps. */
export function lapHandAngle(laps: number, target: number | null): number {
  if (target !== null && target > 0) return Math.min(1, laps / target) * 360;
  return ((laps % LAPS_PER_TURN) / LAPS_PER_TURN) * 360;
}

/** The lap under way in hundredths: `4.37`, `1:04.00`; `–` if unknown. */
export function formatRunning(ms: number | null): string {
  if (ms === null) return '–';
  const minutes = Math.floor(ms / 60_000);
  const seconds = Math.floor((ms % 60_000) / 1_000);
  const hundredths = pad(Math.floor((ms % 1_000) / 10));
  return minutes > 0 ? `${minutes}:${pad(seconds)}.${hundredths}` : `${seconds}.${hundredths}`;
}

interface Lap {
  laps: number;
  /** The lap's time until `since`; `null` if its start was not seen. */
  base: number | null;
  /** When, on this browser's clock, the lap last went on running;
   * `null` while it stands. */
  since: number | null;
}

/** The lap under way on each lane, timed in the browser. */
export class RunningLaps {
  #lanes = new Map<number, Lap>();
  /** The heat the laps are of, in a race in heats. */
  #heat: number | null = null;

  /** Takes in `snapshot`, received at `now` on this browser's clock (ms). */
  observe(snapshot: Snapshot, now: number) {
    const heat = snapshot.meeting?.shown_heat ?? null;
    // In setup, or the next heat on show but not started yet.
    const waiting =
      snapshot.state === 'setup' ||
      (snapshot.state === 'between_runs' &&
        heat !== null &&
        heat === snapshot.meeting?.current_heat);
    if (waiting || heat !== this.#heat) this.#lanes.clear();
    this.#heat = heat;
    if (waiting) return;
    const live = snapshot.state === 'running';
    for (const standing of snapshot.standings) {
      const before = this.#lanes.get(standing.lane);
      const since = live ? now : null;
      if (before === undefined || standing.laps < before.laps) {
        // Every lap so far is known: the lap under way began after them.
        const known = standing.recent_laps_ms.length === standing.laps;
        const driven = standing.recent_laps_ms.reduce((sum, lap) => sum + lap, 0);
        const base = known ? Math.max(0, snapshot.elapsed_ms - driven) : null;
        this.#lanes.set(standing.lane, { laps: standing.laps, base, since });
      } else if (standing.laps > before.laps) {
        this.#lanes.set(standing.lane, { laps: standing.laps, base: 0, since });
      } else if (live && before.since === null) {
        before.since = now;
      } else if (!live && before.since !== null) {
        if (before.base !== null) before.base += now - before.since;
        before.since = null;
      }
    }
  }

  /** The time of the lap under way on `lane` at `now`, in ms; `null` if
   * unknown. */
  running(lane: number, now: number): number | null {
    const lap = this.#lanes.get(lane);
    if (lap === undefined || lap.base === null) return null;
    return lap.base + (lap.since === null ? 0 : now - lap.since);
  }
}
