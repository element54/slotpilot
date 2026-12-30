// The analog chronograph: per lane a stopwatch whose hand runs with the
// lap under way, a grey hand at the last lap, the best lap marked on the
// rim, and small dials for the lap count and the tank.
//
// The view times the lap under way itself from the snapshot in which a
// new lap showed up, so the hand runs smoothly between snapshots; a lap it
// did not see begin it takes from the snapshot's timing of it
// (`lap_clock`), else from the laps so far if all are known. In a race
// that timing is the race's own, so the watch also takes it at a resume:
// a lap the race profile keeps through a pause has the pause in it, one
// it drops is gone. A driver without a lap under way has the hand at rest
// on the last lap. The hand is for watching only; every time written down
// comes from the track controller.

import { pad } from '../format';
import { currentHeat, shownHeat } from '../meeting';
import type { Snapshot, Standing } from '../protocol';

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
  /** The laps timed when it began (`Standing.timed_laps`): a pass adds
   * one, a lap penalty or laps added by hand none. */
  laps: number;
  /** The lap's time until `since`; `null` if its start was not seen. */
  base: number | null;
  /** When, on this browser's clock, the lap last went on running;
   * `null` while it stands. */
  since: number | null;
}

/** Whether a driver has a lap under way: not once they have finished,
 * are disqualified or knocked out, nor when the run is over, nor while
 * others qualify. */
function drives(snapshot: Snapshot, standing: Standing): boolean {
  if (snapshot.state !== 'running' && snapshot.state !== 'paused') return false;
  if (standing.finished || standing.disqualified || standing.knocked_out) return false;
  return snapshot.kind !== 'qualifying' || snapshot.qualifying.run.includes(standing.lane);
}

/** How long the lap under way of `standing` has run at `snapshot`, for a
 * lap whose start the view did not see: as the service timed it where the
 * snapshot says (`lap_clock`), else worked out when every lap so far is
 * known, the lap under way beginning after them; `null` if neither
 * tells. */
function startedLap(snapshot: Snapshot, standing: Standing): number | null {
  if (standing.lap_clock !== undefined) return standing.lap_clock.running_ms;
  if (standing.recent_laps_ms.length !== standing.timed_laps) return null;
  const driven = standing.recent_laps_ms.reduce((sum, lap) => sum + lap, 0);
  return Math.max(0, snapshot.elapsed_ms - driven);
}

/** How often the watches move while a run is under way, in ms. */
export const TICK_MS = 50;

/** Whether the watches tick in the state `state`: only while the run is
 * under way, since a lap is timed only then; at rest (setup, a pause,
 * between runs, over) every hand stands still, and the next snapshot
 * draws it. */
export function watchesTick(state: Snapshot['state']): boolean {
  return state === 'running';
}

/** Snapshots come ten times a second while a run is live: after a longer
 * gap the connection was lost or stalled. */
const GAP_MS = 1_000;

/** The lap under way on each lane, timed in the browser. */
export class RunningLaps {
  #lanes = new Map<number, Lap>();
  /** The heat (or run of a qualifying) the laps are of (`shownHeat`). */
  #heat: number | null = null;
  /** When the last snapshot came, if the run was live then. */
  #live: number | null = null;

  /** Takes in `snapshot`, received at `now` on this browser's clock (ms). */
  observe(snapshot: Snapshot, now: number) {
    const heat = shownHeat(snapshot);
    // In setup, or the next heat on show but not started yet.
    const waiting =
      snapshot.state === 'setup' ||
      (snapshot.state === 'between_runs' && heat !== null && heat === currentHeat(snapshot));
    if (waiting || heat !== this.#heat) this.#lanes.clear();
    this.#heat = heat;
    const live = snapshot.state === 'running';
    // The lap under way as a race times it: its own, which the watch
    // follows also at a resume.
    const racing = snapshot.kind === 'race' || snapshot.kind === 'mini';
    const gap = this.#live !== null && now - this.#live > GAP_MS;
    this.#live = live ? now : null;
    if (waiting) return;
    for (const standing of snapshot.standings) {
      if (!drives(snapshot, standing)) {
        this.#lanes.delete(standing.lane);
        continue;
      }
      const before = this.#lanes.get(standing.lane);
      const since = live ? now : null;
      // A pass during a gap was not seen when it happened.
      // By the laps timed: a penalty or laps added by hand change the
      // count, not the lap under way.
      const timed = standing.timed_laps;
      const unseen = gap && before !== undefined && timed > before.laps;
      if (before === undefined || timed < before.laps || unseen) {
        this.#lanes.set(standing.lane, {
          laps: timed,
          base: startedLap(snapshot, standing),
          since,
        });
      } else if (timed > before.laps) {
        this.#lanes.set(standing.lane, { laps: timed, base: 0, since });
      } else if (live && (before.base === null || (before.since === null && racing))) {
        // A lap not known yet, now timed; in a race at the resume the
        // lap as the race profile keeps or drops it.
        const told = standing.lap_clock?.running_ms;
        if (told !== undefined && (told !== null || racing)) before.base = told;
        before.since = now;
      } else if (live && before.since === null) {
        before.since = now;
      } else if (!live && before.since !== null) {
        if (before.base !== null) before.base += now - before.since;
        before.since = null;
      }
    }
  }

  /** The time of the lap under way on `lane` at `now`, in ms; `null` if
   * unknown or none is. */
  running(lane: number, now: number): number | null {
    const lap = this.#lanes.get(lane);
    if (lap === undefined || lap.base === null) return null;
    return lap.base + (lap.since === null ? 0 : now - lap.since);
  }

  /** What the watch of a driver shows at `now`: the lap under way, or at
   * rest the last lap (`last`) when none is. Without either there is no
   * time. */
  reading(
    standing: Pick<Standing, 'lane' | 'last_lap_ms'>,
    now: number,
  ): { last: boolean; ms: number | null } {
    if (!this.#lanes.has(standing.lane) && standing.last_lap_ms !== null) {
      return { last: true, ms: standing.last_lap_ms };
    }
    return { last: false, ms: this.running(standing.lane, now) };
  }
}
