// The chart of lap times over the laps, as the analysis of a saved result
// (analysis.ts) and the race views' block `lap-chart` draw it: the time
// axis from the fastest lap to the slowest that was not disturbed, in round
// steps, the laps labelled along the bottom, and a line per lane. Without
// any import of the app's pages, so that a race view can use it.

/** Laps this much slower than a lane's usual lap were disturbed (a pause,
 * an off, a stop to refuel): they are left out of the average, and the
 * chart cuts them off at the top. How even the laps were is the service's
 * consistency rating instead. */
export const DISTURBED_FACTOR = 1.3;

/** The middle of `values`; `null` for none. */
export function median(values: number[]): number | null {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

/** The lap time axis, in seconds: from `min` up to `max` in `step`s. */
export interface TimeScale {
  min: number;
  max: number;
  step: number;
}

/** Round steps the time axis may use. */
const TIME_STEPS = [0.1, 0.2, 0.25, 0.5, 1, 2, 5, 10, 20, 30, 60, 120];
/** The most steps the time axis has. */
const MAX_TIME_STEPS = 4;

/** A lap time in a chart; `null` for a lap off pace, whose time says
 * nothing: the line has a gap there. */
export type ChartTime = number | null;

/** `times` for a chart, without those of the laps `offPace` names,
 * counting from 1 (`laps_off_pace`). */
export function timesAtPace(
  times: readonly number[],
  offPace: readonly number[] = [],
): ChartTime[] {
  return times.map((time, index) => (offPace.includes(index + 1) ? null : time));
}

/** An SVG path through `times`, each placed by `x` (by its index) and `y`,
 * with a gap at each `null`; a lap between two gaps is a dot (with round
 * line ends). */
export function pathOf(
  times: readonly ChartTime[],
  x: (index: number) => number,
  y: (time: number) => number,
): string {
  return times
    .map((time, index) => {
      if (time === null) return '';
      const alone = (times[index - 1] ?? null) === null;
      const dot = alone && index > 0 && (times[index + 1] ?? null) === null ? 'h0' : '';
      return `${alone ? 'M' : 'L'}${x(index)} ${y(time)}${dot}`;
    })
    .join('');
}

/** A time axis for the lap times of all lanes: from the fastest lap to the
 * slowest that was not disturbed, in round steps. */
export function timeScale(lanes: readonly (readonly ChartTime[])[]): TimeScale {
  const all = lanes.flat().filter((time) => time !== null);
  const usual = median(all);
  if (usual === null) return { min: 0, max: 10, step: 5 };
  const low = Math.min(...all);
  const high = Math.max(low, Math.min(Math.max(...all), usual * DISTURBED_FACTOR));
  return niceScale(low, high);
}

/** An axis from `low` to `high` in round steps, the smallest of `steps`
 * that needs no more than four of them. */
export function niceScale(low: number, high: number, steps = TIME_STEPS): TimeScale {
  // Float steps: round to the millisecond before comparing.
  const at = (value: number) => Math.round(value * 1_000) / 1_000;
  for (const step of steps) {
    const min = at(Math.floor(at(low / step)) * step);
    let max = at(Math.ceil(at(high / step)) * step);
    if (max === min) max = at(min + step);
    if (Math.round((max - min) / step) <= MAX_TIME_STEPS) return { min, max, step };
  }
  const step = steps[steps.length - 1];
  return { min: Math.floor(low / step) * step, max: Math.ceil(high / step) * step + step, step };
}

/** The seconds written at the steps of the time axis, slowest first. */
export function timeTicks(scale: TimeScale): number[] {
  const count = Math.round((scale.max - scale.min) / scale.step);
  return Array.from(
    { length: count + 1 },
    (_, index) => Math.round((scale.max - index * scale.step) * 1_000) / 1_000,
  );
}

/** Round steps between the labelled laps. */
const LAP_STEPS = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1_000];
/** The most labelled laps, besides the first and the last. */
const MAX_LAP_TICKS = 6;

/** The laps labelled on the lap axis of a chart up to lap `laps`: the
 * first, round ones and the last. */
export function lapTicks(laps: number): number[] {
  if (laps <= 1) return [1];
  const step = LAP_STEPS.find((candidate) => laps / candidate <= MAX_LAP_TICKS) ?? laps;
  const ticks = new Set([1]);
  for (let lap = step; lap < laps; lap += step) {
    if (laps - lap >= step / 2) ticks.add(lap);
  }
  ticks.add(laps);
  return [...ticks];
}

const round = (value: number) => Math.round(value * 10) / 10 + 0;

/** The horizontal position of lap `lap` (counted from 1) on a chart
 * `width` wide showing `laps` laps. */
export function lapX(lap: number, laps: number, width: number): number {
  return laps <= 1 ? 0 : round(((lap - 1) * width) / (laps - 1));
}

/** The vertical position of a lap of `time` seconds on a chart `height`
 * high: fast laps low, held at the edges. */
export function timeY(time: number, scale: TimeScale, height: number): number {
  const share = (scale.max - time) / (scale.max - scale.min);
  return round(Math.min(1, Math.max(0, share)) * height);
}

/** An SVG path through the lap times of one lane. */
export function chartPath(
  times: readonly ChartTime[],
  scale: TimeScale,
  laps: number,
  width: number,
  height: number,
): string {
  return pathOf(
    times,
    (index) => lapX(index + 1, laps, width),
    (time) => timeY(time, scale, height),
  );
}
