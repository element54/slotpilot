// Lightning in the rain over a race view: now and then the whole view
// brightens in a double flicker while a bolt flashes down from the top.
// When the rain begins while the view is open, two strikes mark it, one on
// the left and one on the right; after that one every 10 to 20 seconds,
// left and right in turn, for as long as it rains. A view that opens (or
// comes back) while it already rains gets only those. No strikes once the
// rain stops; one that is flashing finishes. Never more than two
// brightenings in a second: a strike brightens twice, and strikes are more
// than a second apart. Sizes on the rain's 1280 × 720 draft. The overlay
// (`views/RainOverlay.svelte`) only draws what these say.

import { DRAFT_HEIGHT, FADE_IN_MS, type RainPhase } from './rain';

/** When the two strikes that mark the rain's beginning come, after it
 * began, and the shortest and longest time between the strikes after
 * them, in milliseconds. */
export const OPENING_MS = [600, 2_200] as const;
export const MIN_GAP_MS = 10_000;
export const MAX_GAP_MS = 20_000;

/** The brightening: its opacity at its peak; how long it holds it, how long
 * it takes to sink to `DIP` of it, when it flares up again to `FLARE` of it
 * and when it starts to fade out from there, and how long that takes. */
export const PEAK = 0.5;
export const DIP = 0.15;
export const FLARE = 0.7;
export const HOLD_MS = 70;
export const SINK_MS = 60;
export const FLARE_AT_MS = 150;
export const FADE_AT_MS = 230;
export const FLASH_FADE_MS = 700;

/** When a strike brightens the view, after its start: the two flickers. */
export const BRIGHTENINGS_MS = [0, FLARE_AT_MS] as const;

/** How long the bolt is seen, and how long it then fades. */
export const BOLT_MS = 330;
export const BOLT_FADE_MS = 120;

/** How long a strike lasts, bolt and brightening. */
export const STRIKE_MS = Math.max(FADE_AT_MS + FLASH_FADE_MS, BOLT_MS + BOLT_FADE_MS);

/** Where a bolt starts across the view, as a share of its width, on each
 * side, and how far that varies either way. */
export const SIDE_SHARE = { left: 0.26, right: 0.75 } as const;
export const SIDE_JITTER = 0.05;

/** A bolt on the draft: it starts `BOLT_TOP` above the top edge and goes
 * down to `BOLT_REACH` of the height, in segments `MIN_STEP`–`MAX_STEP`
 * down, each up to `JITTER` sideways and `LEAN` to the left. A branch
 * leaves it at its point `BRANCH_FROM` and goes down to the right in
 * `BRANCH_STEPS` short segments. */
export const BOLT_TOP = 8;
export const BOLT_REACH = 0.6;
export const MIN_STEP = 18;
export const MAX_STEP = 48;
export const JITTER = 28;
export const LEAN = 5;
export const BRANCH_FROM = 5;
export const BRANCH_STEPS = 6;
export const BRANCH_MIN_STEP = 10;
export const BRANCH_MAX_STEP = 24;
export const BRANCH_MIN_SIDE = 4;
export const BRANCH_MAX_SIDE = 20;

/** How the bolt is drawn on the draft: a wide glow under a thin core, for
 * the bolt and for its branch. */
export const GLOW_WIDTH = 14;
export const CORE_WIDTH = 3;
export const BRANCH_GLOW_WIDTH = 8;
export const BRANCH_CORE_WIDTH = 1.5;

export type Side = 'left' | 'right';

/** A bolt: where it starts across the view (a share of its width), and its
 * points as x, y pairs in draft pixels from there (the y from the top
 * edge), the bolt's and its branch's. */
export interface Bolt {
  share: number;
  main: number[];
  branch: number[];
}

/** A strike: of the rain that began at `since`, its `index`-th; when it
 * comes, on which side, and its bolt. */
export interface Strike {
  since: number;
  index: number;
  at: number;
  side: Side;
  bolt: Bolt;
}

const clamp = (value: number) => Math.min(1, Math.max(0, value));
const lerp = (from: number, to: number, share: number) => from + (to - from) * share;
const smooth = (share: number) => share * share * (3 - 2 * share);
const other = (side: Side): Side => (side === 'left' ? 'right' : 'left');

/** A bolt on `side`, from `random` (0 to below 1, as `Math.random`). */
export function makeBolt(side: Side, random: () => number = Math.random): Bolt {
  const share = SIDE_SHARE[side] + lerp(-SIDE_JITTER, SIDE_JITTER, random());
  const bottom = BOLT_REACH * DRAFT_HEIGHT;
  let x = 0;
  let y = -BOLT_TOP;
  const main = [x, y];
  while (y < bottom) {
    y += lerp(MIN_STEP, MAX_STEP, random());
    x += lerp(-JITTER, JITTER, random()) - LEAN;
    main.push(x, y);
  }
  x = main[2 * BRANCH_FROM];
  y = main[2 * BRANCH_FROM + 1];
  const branch = [x, y];
  for (let step = 0; step < BRANCH_STEPS; step++) {
    y += lerp(BRANCH_MIN_STEP, BRANCH_MAX_STEP, random());
    x += lerp(BRANCH_MIN_SIDE, BRANCH_MAX_SIDE, random());
    branch.push(x, y);
  }
  return { share, main, branch };
}

/** The strike after `previous` in the rain `phase`, from `random`; the
 * rain's first when `previous` is `null` or of an earlier rain; `null`
 * while it does not rain. */
export function nextStrike(
  phase: RainPhase,
  previous: Strike | null,
  random: () => number = Math.random,
): Strike | null {
  if (phase.kind !== 'rain') return null;
  const since = phase.since;
  const gap = () => lerp(MIN_GAP_MS, MAX_GAP_MS, random());
  const strike = (index: number, at: number, side: Side): Strike => ({
    since,
    index,
    at,
    side,
    bolt: makeBolt(side, random),
  });
  if (previous === null || previous.since !== since) {
    if (phase.burst) return strike(0, since + OPENING_MS[0], 'left');
    const at = since + FADE_IN_MS + gap();
    return strike(0, at, random() < 0.5 ? 'left' : 'right');
  }
  const index = previous.index + 1;
  if (phase.burst && index < OPENING_MS.length) {
    return strike(index, since + OPENING_MS[index], other(previous.side));
  }
  return strike(index, previous.at + gap(), other(previous.side));
}

/** The lightning as a view follows it: the strike flashing, if any, and
 * the one coming. */
export interface Lightning {
  current: Strike | null;
  next: Strike | null;
}

export function newLightning(): Lightning {
  return { current: null, next: null };
}

/** Moves `lightning` on to `now` in the rain `phase` and gives the strike
 * to draw, if any. A strike is only shown within its own time: one missed
 * (the view was not drawn then) is skipped, so that the strikes shown keep
 * the schedule's distances. */
export function stepLightning(
  lightning: Lightning,
  phase: RainPhase,
  now: number,
  random: () => number = Math.random,
): Strike | null {
  if (phase.kind !== 'rain') {
    lightning.next = null;
  } else if (lightning.next === null || lightning.next.since !== phase.since) {
    lightning.next = nextStrike(phase, null, random);
  }
  while (lightning.next !== null && now >= lightning.next.at) {
    lightning.current = lightning.next;
    lightning.next = nextStrike(phase, lightning.current, random);
  }
  const current = lightning.current;
  if (current !== null && now >= current.at + STRIKE_MS) lightning.current = null;
  return lightning.current;
}

/** How bright the view is `elapsed` ms after a strike began, 0 to `PEAK`. */
export function flashAlpha(elapsed: number): number {
  if (elapsed < 0) return 0;
  if (elapsed < HOLD_MS) return PEAK;
  if (elapsed < FLARE_AT_MS) {
    return PEAK * lerp(1, DIP, smooth(clamp((elapsed - HOLD_MS) / SINK_MS)));
  }
  if (elapsed < FADE_AT_MS) return PEAK * FLARE;
  return PEAK * FLARE * (1 - smooth(clamp((elapsed - FADE_AT_MS) / FLASH_FADE_MS)));
}

/** How visible the bolt is `elapsed` ms after a strike began, 0 to 1. */
export function boltAlpha(elapsed: number): number {
  if (elapsed < 0) return 0;
  if (elapsed < BOLT_MS) return 1;
  return 1 - clamp((elapsed - BOLT_MS) / BOLT_FADE_MS);
}
