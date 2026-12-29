// The analog vintage board: per lane a panel with a meter of the last
// lap against the driver's own average, a tank meter and the laps on flip
// digits; beside them a race clock with the time or laps done.

import type { Snapshot, Standing } from '../protocol';
import { raceClock } from './clock';

/** Where the meters' needles turn, in degrees from twelve o'clock. */
export const METER_END = 60;

/** Round ranges of the average meter, in seconds either way. */
const DELTA_RANGES = [0.25, 0.5, 1, 2, 5];
/** The average meter reaches at least this share of the best lap. */
const DELTA_SHARE = 0.05;

/** The last lap against the average of the laps before it (of those the
 * snapshot carries whose times count), in seconds: below 0 faster. `null`
 * before two laps. */
export function deltaToAverage(standing: Standing): number | null {
  const first = standing.timed_laps - standing.recent_laps_ms.length;
  const laps = standing.recent_laps_ms.filter(
    (_, index) => !standing.laps_off_pace?.includes(first + index + 1),
  );
  if (laps.length < 2) return null;
  const before = laps.slice(0, -1);
  const average = before.reduce((sum, lap) => sum + lap, 0) / before.length;
  return (laps[laps.length - 1] - average) / 1_000;
}

/** How far either way the average meter reaches, in seconds. */
export function deltaRange(bestMs: number | null): number {
  if (bestMs === null) return 0.5;
  const needed = (bestMs / 1_000) * DELTA_SHARE;
  return DELTA_RANGES.find((range) => range >= needed) ?? DELTA_RANGES[DELTA_RANGES.length - 1];
}

/** The labels of the average meter, from faster to slower. */
export function deltaLabels(range: number): string[] {
  const label = (value: number) =>
    value === 0 ? '0' : `${value < 0 ? '−' : '+'}${Number(Math.abs(value).toFixed(3))}`;
  return [-1, -0.5, 0, 0.5, 1].map((share) => label(share * range));
}

/** The angle of a meter's needle for `value` out of ±`range`, held at
 * the ends; upright without a value. */
export function meterAngle(value: number | null, range: number): number {
  if (value === null) return 0;
  return Math.min(1, Math.max(-1, value / range)) * METER_END;
}

/** The angle of the tank meter's needle: empty left, full right. */
export function tankAngle(percent: number): number {
  return -METER_END + (Math.min(100, Math.max(0, percent)) * 2 * METER_END) / 100;
}

/** The race clock's face: ten steps round, a hand and whether the part
 * done is shaded. */
interface ClockFace {
  labels: string[];
  angle: number;
  done: boolean;
}

const STEPS = 10;

function face(total: number, progress: number): ClockFace {
  return {
    labels: Array.from({ length: STEPS }, (_, index) =>
      String(Number(((index * total) / STEPS).toFixed(1))),
    ),
    angle: progress * 360,
    done: true,
  };
}

/** The race clock: minutes of a session with a time limit, the leader's
 * laps of a lap race, else a second hand. `elapsed` is the race clock
 * (`raceClock`). */
export function clockFace(snapshot: Snapshot, elapsed = snapshot.elapsed_ms): ClockFace {
  const clock = raceClock(snapshot, elapsed);
  if (clock.laps !== null && clock.progress !== null) {
    return face(clock.laps.total, clock.progress);
  }
  if (clock.counts === 'remaining' && clock.progress !== null) {
    const total = elapsed + clock.ms;
    return face(total / 60_000, clock.progress);
  }
  return {
    labels: Array.from({ length: STEPS }, (_, index) => String((index * 60) / STEPS)),
    angle: ((elapsed % 60_000) / 60_000) * 360,
    done: false,
  };
}
