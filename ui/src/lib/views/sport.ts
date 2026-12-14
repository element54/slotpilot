// The analog view with sports gauges: per lane a large dial whose needle
// shows the last lap time, a small fuel gauge and the lap count on flip
// digits.

import { SLOW_LAP_FACTOR } from './cockpit';

/** Where the lap time dial begins and ends, in degrees from twelve o'clock. */
export const DIAL_START = -135;
export const DIAL_END = 135;

/** The lap time dial: `steps` major ticks of `step_ms` from `min_ms`. */
interface LapScale {
  min_ms: number;
  step_ms: number;
  steps: number;
}

/** Major ticks on the lap time dial. */
const STEPS = 6;
/** The round steps the dial may use between major ticks. */
const NICE_STEPS_MS = [
  100, 200, 250, 500, 1_000, 2_000, 2_500, 5_000, 10_000, 20_000, 30_000, 60_000,
];
/** The dial begins a little below the fastest lap… */
const BELOW = 0.9;
/** …and reaches at least this far above it. */
const ABOVE = 1.25;
/** The fastest lap assumed before there is one. */
const DEFAULT_FASTEST_MS = 6_000;

/** A dial shared by all lanes, so that their needles compare: around the
 * fastest lap of all lanes, in the finest round step that reaches far
 * enough above it. */
export function lapScale(fastestMs: number | null): LapScale {
  const fastest = fastestMs ?? DEFAULT_FASTEST_MS;
  for (const step of NICE_STEPS_MS) {
    const min = Math.floor((fastest * BELOW) / step) * step;
    if (min + STEPS * step >= fastest * ABOVE) return { min_ms: min, step_ms: step, steps: STEPS };
  }
  const step = NICE_STEPS_MS[NICE_STEPS_MS.length - 1];
  return { min_ms: Math.floor((fastest * BELOW) / step) * step, step_ms: step, steps: STEPS };
}

const maxMs = (scale: LapScale) => scale.min_ms + scale.steps * scale.step_ms;

/** The seconds written at the major ticks: `5`, `5.5`, `6`. */
export function scaleLabels(scale: LapScale): string[] {
  return Array.from({ length: scale.steps + 1 }, (_, index) =>
    String(Number(((scale.min_ms + index * scale.step_ms) / 1_000).toFixed(3))),
  );
}

/** The angle of the needle for a lap of `ms`, held at the ends of the dial;
 * at the start without a lap. */
export function lapAngle(ms: number | null, scale: LapScale): number {
  if (ms === null) return DIAL_START;
  const share = (ms - scale.min_ms) / (maxMs(scale) - scale.min_ms);
  const clamped = Math.min(1, Math.max(0, share));
  return DIAL_START + clamped * (DIAL_END - DIAL_START) + 0;
}

/** Laps this much slower than the personal best still count as good. */
const GOOD_LAP_FACTOR = 1.03;

/** A range of lap times marked on the dial. */
export interface Band {
  from_ms: number;
  to_ms: number;
}

/** The good laps: from the personal best to a little slower. */
export function goodBand(bestMs: number | null): Band | null {
  if (bestMs === null) return null;
  return { from_ms: bestMs, to_ms: Math.round(bestMs * GOOD_LAP_FACTOR) };
}

/** The slow laps, as the cockpit marks them, to the end of the dial;
 * `null` if they lie beyond it. */
export function slowBand(bestMs: number | null, scale: LapScale): Band | null {
  if (bestMs === null) return null;
  const from = Math.round(bestMs * SLOW_LAP_FACTOR);
  const to = maxMs(scale);
  return from < to ? { from_ms: from, to_ms: to } : null;
}

/** The angle of the fuel needle: empty at the left, full at the right. */
export function fuelAngle(percent: number): number {
  return -90 + (Math.min(100, Math.max(0, percent)) * 180) / 100;
}

/** The size of the last lap time on the dial: large, but within the open
 * end of the scale, which is about 232 wide. */
export function readoutSize(text: string): number {
  return Math.min(64, Math.floor(232 / (0.6 * text.length)));
}

/** The flip digits of the lap count: at least two, and as many as the
 * target has. */
export function lapDigits(laps: number, target: number | null): string[] {
  const width = Math.max(2, String(target ?? 0).length);
  return [...String(laps).padStart(width, '0')];
}
