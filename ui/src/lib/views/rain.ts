// Rain falling over a race view while it rains in the run: thin slanted
// streaks and a faint veil. When the rain begins while the view is open, a
// stronger burst for a few seconds, then calmer for as long as it rains;
// when it stops, it fades out. A view that opens (or comes back after a lost
// connection) while it already rains fades in calm, without a burst. The
// sizes follow the screen, measured on a 1280 × 720 draft, so that it looks
// the same on every display. The overlay (`views/RainOverlay.svelte`) only
// draws what these say.

import { showsLanes, type Design } from './route';

/** Whether `design` shows the rain: every design with lanes but the phone
 * and the tower, which keep only their banner. */
export function hasRainEffect(design: Design): boolean {
  return showsLanes(design) && design !== 'phone' && design !== 'tower';
}

/** The draft the sizes are measured on. */
export const DRAFT_WIDTH = 1280;
export const DRAFT_HEIGHT = 720;

/** How long the burst lasts at full strength, how long it eases to the
 * calm rain, how long the calm rain fades in and how long the rain fades
 * out when it stops, in milliseconds. A burst comes up quickly, in
 * `BURST_RAMP_MS`. */
export const BURST_MS = 5_000;
export const EASE_MS = 3_000;
export const FADE_IN_MS = 1_500;
export const FADE_OUT_MS = 4_000;
export const BURST_RAMP_MS = 400;

/** Streaks on the draft's screen, and their opacity, in the burst and in
 * the calm rain. */
export const BURST = { density: 170, alpha: 1 } as const;
export const CALM = { density: 70, alpha: 0.65 } as const;

/** A streak on the draft: its width, its length (random between), how long
 * it takes to fall across the screen (random between), and how far it goes
 * sideways (to the left) for each pixel down. */
export const STREAK_WIDTH = 3;
export const MIN_LENGTH = 16;
export const MAX_LENGTH = 38;
export const MIN_FALL_MS = 550;
export const MAX_FALL_MS = 1_000;
export const DRIFT = 190 / 880;

/** Where the rain is: dry; raining since `since` (with a burst or fading in
 * calm, starting from the fade `from`); or stopped at `since`, fading out
 * from the look it had then. */
export type RainPhase =
  | { kind: 'dry' }
  | { kind: 'rain'; since: number; burst: boolean; from: number }
  | { kind: 'ending'; since: number; from: RainLook };

/** What the rain looks like at a moment: `density` streaks on the draft's
 * screen, each at opacity `alpha`; all of it, the veil too, faded by
 * `fade` (0 to 1). */
export interface RainLook {
  density: number;
  alpha: number;
  fade: number;
}

/** The rain as a view follows it: its phase, and whether the weather seen
 * last was known (`false` before the first snapshot and while the
 * connection is lost), so that rain seen first is no change. */
export interface Rain {
  phase: RainPhase;
  known: boolean;
}

/** A view that has seen no weather yet. */
export function newRain(): Rain {
  return { phase: { kind: 'dry' }, known: false };
}

const clamp = (value: number) => Math.min(1, Math.max(0, value));
const lerp = (from: number, to: number, share: number) => from + (to - from) * share;
const smooth = (share: number) => share * share * (3 - 2 * share);

/** The rain after the weather was seen at `now` as `raining`; `null`: not
 * known (no snapshot, or the connection is lost), which changes nothing
 * on screen. */
export function observeRain(rain: Rain, raining: boolean | null, now: number): Rain {
  if (raining === null) return rain.known ? { ...rain, known: false } : rain;
  const phase = rain.phase;
  if (raining) {
    if (phase.kind === 'rain') return rain.known ? rain : { phase, known: true };
    const from = rainLook(phase, now)?.fade ?? 0;
    return { phase: { kind: 'rain', since: now, burst: rain.known, from }, known: true };
  }
  if (phase.kind === 'rain') {
    const from = rainLook(phase, now) ?? { ...CALM, fade: 0 };
    return { phase: { kind: 'ending', since: now, from }, known: true };
  }
  return rain.known ? rain : { phase, known: true };
}

/** The rain once the view moved in time (a replay jumped, began or
 * ended): the weather seen next counts as seen first, so rain it shows
 * fades in calm, without a burst, and rain that goes on stays. */
export function forgetRain(rain: Rain): Rain {
  return rain.known ? { ...rain, known: false } : rain;
}

/** How the rain looks at `now`; `null`: nothing to draw (dry, or faded out
 * after it stopped). */
export function rainLook(phase: RainPhase, now: number): RainLook | null {
  switch (phase.kind) {
    case 'dry':
      return null;
    case 'ending': {
      const share = (now - phase.since) / FADE_OUT_MS;
      if (share >= 1) return null;
      return { ...phase.from, fade: phase.from.fade * (1 - clamp(share)) };
    }
    case 'rain': {
      const elapsed = Math.max(0, now - phase.since);
      const fade = lerp(phase.from, 1, clamp(elapsed / (phase.burst ? BURST_RAMP_MS : FADE_IN_MS)));
      const burst = phase.burst ? 1 - smooth(clamp((elapsed - BURST_MS) / EASE_MS)) : 0;
      return {
        density: lerp(CALM.density, BURST.density, burst),
        alpha: lerp(CALM.alpha, BURST.alpha, burst),
        fade,
      };
    }
  }
}

/** The rain's field on a screen of `width` × `height` CSS pixels. Streaks
 * fall along a slanted axis: drawn in a frame turned by `angle`, a streak
 * stands at `u` across and falls down `v`. The field covers the whole
 * screen in that frame: `u` from 0 to `uSpan`, `v` from `vStart` over
 * `vSpan`. */
export interface RainField {
  width: number;
  height: number;
  /** One pixel of the draft, in CSS pixels. */
  unit: number;
  angle: number;
  cos: number;
  sin: number;
  uSpan: number;
  vStart: number;
  vSpan: number;
  /** How much larger the field is than the screen: streaks outside it are
   * not seen. */
  coverage: number;
}

/** The field of a screen of `width` × `height` CSS pixels. */
export function rainField(width: number, height: number): RainField {
  const unit = height / DRAFT_HEIGHT;
  const angle = Math.atan(DRIFT);
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  // The screen's corners in the turned frame (u = x cos + y sin,
  // v = y cos - x sin): u from 0 to the far corner, v from the top right
  // to the bottom left.
  const uSpan = width * cos + height * sin;
  const vStart = -width * sin;
  const vSpan = height * cos + width * sin;
  const area = width * height;
  return {
    width,
    height,
    unit,
    angle,
    cos,
    sin,
    uSpan,
    vStart,
    vSpan,
    coverage: area > 0 ? (uSpan * vSpan) / area : 1,
  };
}

/** How many streaks to draw for `density` streaks on the draft's screen:
 * as many on the screen as the draft would have on the same area, counted
 * in draft pixels, so that every display looks alike, and more for the
 * parts of the field that are off the screen. */
export function streakCount(density: number, field: RainField): number {
  if (field.unit <= 0) return 0;
  const draftArea = (field.width / field.unit) * (field.height / field.unit);
  return Math.round(((density * draftArea) / (DRAFT_WIDTH * DRAFT_HEIGHT)) * field.coverage);
}

/** One streak: where it falls across the field (0 to 1), where in its fall
 * it starts (0 to 1), how long it takes to fall across the screen and how
 * long it is, in draft pixels. */
export interface Streak {
  u: number;
  offset: number;
  fallMs: number;
  length: number;
}

/** `count` streaks, from `random` (0 to below 1, as `Math.random`). */
export function makeStreaks(count: number, random: () => number = Math.random): Streak[] {
  return Array.from({ length: count }, () => ({
    u: random(),
    offset: random(),
    fallMs: lerp(MIN_FALL_MS, MAX_FALL_MS, random()),
    length: lerp(MIN_LENGTH, MAX_LENGTH, random()),
  }));
}

/** Where the top of `streak` is at `now` along the fall, in the turned
 * frame: it falls the screen's height in its `fallMs`, enters above the
 * field and leaves below it, and starts again, endlessly. */
export function streakTop(streak: Streak, field: RainField, now: number): number {
  const length = streak.length * field.unit;
  const travel = field.vSpan + length;
  if (travel <= 0 || field.height <= 0) return field.vStart - length;
  const progress = (now * field.height) / streak.fallMs / travel + streak.offset;
  return field.vStart - length + (progress - Math.floor(progress)) * travel;
}
