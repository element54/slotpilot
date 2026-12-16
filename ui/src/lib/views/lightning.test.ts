import { describe, expect, it } from 'vitest';
import {
  BOLT_FADE_MS,
  BOLT_MS,
  BOLT_REACH,
  BOLT_TOP,
  BRANCH_FROM,
  BRANCH_STEPS,
  BRIGHTENINGS_MS,
  DIP,
  FADE_AT_MS,
  FLARE,
  FLARE_AT_MS,
  FLASH_FADE_MS,
  HOLD_MS,
  JITTER,
  LEAN,
  MAX_GAP_MS,
  MAX_STEP,
  MIN_GAP_MS,
  MIN_STEP,
  OPENING_MS,
  PEAK,
  SIDE_JITTER,
  SIDE_SHARE,
  SINK_MS,
  STRIKE_MS,
  boltAlpha,
  flashAlpha,
  makeBolt,
  newLightning,
  nextStrike,
  stepLightning,
  type Strike,
} from './lightning';
import { DRAFT_HEIGHT, FADE_IN_MS, type RainPhase } from './rain';

const burst: RainPhase = { kind: 'rain', since: 1000, burst: true, from: 0 };
const calm: RainPhase = { kind: 'rain', since: 1000, burst: false, from: 0 };

/** A random source that gives `values` in turn, again and again. */
function cycle(...values: number[]): () => number {
  let index = 0;
  return () => values[index++ % values.length];
}

/** A random source that always gives the same numbers for the same seed. */
function seeded(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** The first `count` strikes of `phase`. */
function schedule(phase: RainPhase, count: number, random: () => number): Strike[] {
  const strikes: Strike[] = [];
  let strike = nextStrike(phase, null, random);
  while (strike !== null && strikes.length < count) {
    strikes.push(strike);
    strike = nextStrike(phase, strike, random);
  }
  return strikes;
}

describe('nextStrike', () => {
  it('marks a rain beginning in view with a strike on the left and one on the right', () => {
    const [first, second] = schedule(burst, 2, () => 0.5);
    expect(first).toMatchObject({ since: 1000, index: 0, at: 1000 + OPENING_MS[0], side: 'left' });
    expect(second).toMatchObject({ index: 1, at: 1000 + OPENING_MS[1], side: 'right' });
  });

  it('then strikes every 10 to 20 seconds, left and right in turn', () => {
    const strikes = schedule(burst, 6, seeded(7));
    for (let index = 2; index < strikes.length; index++) {
      const gap = strikes[index].at - strikes[index - 1].at;
      expect(gap).toBeGreaterThanOrEqual(MIN_GAP_MS);
      expect(gap).toBeLessThanOrEqual(MAX_GAP_MS);
      expect(strikes[index].side).not.toBe(strikes[index - 1].side);
    }
    expect(schedule(burst, 3, () => 0)[2].at).toBe(1000 + OPENING_MS[1] + MIN_GAP_MS);
    expect(schedule(burst, 3, () => 0.999999)[2].at).toBeCloseTo(
      1000 + OPENING_MS[1] + MAX_GAP_MS,
      0,
    );
  });

  it('strikes only after the fade-in when it already rained as the view opened', () => {
    const [first, second] = schedule(calm, 2, () => 0);
    expect(first.at).toBe(1000 + FADE_IN_MS + MIN_GAP_MS);
    expect(second.at - first.at).toBe(MIN_GAP_MS);
    expect(second.side).not.toBe(first.side);
    const late = schedule(calm, 1, () => 0.999999)[0];
    expect(late.at).toBeCloseTo(1000 + FADE_IN_MS + MAX_GAP_MS, 0);
  });

  it('does not strike while it is dry or the rain fades out', () => {
    expect(nextStrike({ kind: 'dry' }, null)).toBeNull();
    const ending: RainPhase = {
      kind: 'ending',
      since: 5000,
      from: { density: 70, alpha: 1, fade: 1 },
    };
    const [first] = schedule(burst, 1, Math.random);
    expect(nextStrike(ending, first)).toBeNull();
  });

  it('starts again with the next rain', () => {
    const [old] = schedule(burst, 1, () => 0.5);
    const again: RainPhase = { kind: 'rain', since: 30_000, burst: true, from: 0.5 };
    expect(nextStrike(again, old, () => 0.5)).toMatchObject({
      since: 30_000,
      index: 0,
      at: 30_000 + OPENING_MS[0],
      side: 'left',
    });
  });

  it('never brightens the view more than twice in a second', () => {
    for (const phase of [burst, calm]) {
      for (const random of [() => 0, () => 0.999999, seeded(1), seeded(2), seeded(3)]) {
        const times = schedule(phase, 200, random).flatMap((strike) =>
          BRIGHTENINGS_MS.map((offset) => strike.at + offset),
        );
        for (const start of times) {
          const within = times.filter((time) => time >= start && time <= start + 1000);
          expect(within.length).toBeLessThanOrEqual(2);
        }
      }
    }
  });
});

describe('stepLightning', () => {
  /** Draws frames every `step` ms from `from` to `to` and gives each strike
   * seen with the time it was first drawn. */
  function watch(
    phase: RainPhase,
    from: number,
    to: number,
    step = 16,
    lightning = newLightning(),
  ): { at: number; strike: Strike }[] {
    const seen: { at: number; strike: Strike }[] = [];
    for (let now = from; now <= to; now += step) {
      const strike = stepLightning(lightning, phase, now, () => 0);
      if (strike !== null && seen.at(-1)?.strike !== strike) seen.push({ at: now, strike });
    }
    return seen;
  }

  it('shows the strikes as they come and only while they last', () => {
    const seen = watch(burst, 1000, 30_000);
    expect(seen.map(({ strike }) => strike.at)).toEqual([
      1000 + OPENING_MS[0],
      1000 + OPENING_MS[1],
      1000 + OPENING_MS[1] + MIN_GAP_MS,
      1000 + OPENING_MS[1] + 2 * MIN_GAP_MS,
    ]);
    for (const { at, strike } of seen) expect(at - strike.at).toBeLessThan(16);
    const lightning = newLightning();
    expect(stepLightning(lightning, burst, 1000 + OPENING_MS[0] + 10, () => 0)).not.toBeNull();
    expect(stepLightning(lightning, burst, 1000 + OPENING_MS[0] + STRIKE_MS, () => 0)).toBeNull();
  });

  it('skips strikes missed while the view was not drawn', () => {
    const lightning = newLightning();
    expect(stepLightning(lightning, burst, 1000, () => 0)).toBeNull();
    // Hidden for 30 s: the strikes of that time are not caught up on.
    const now = 31_000;
    expect(stepLightning(lightning, burst, now, () => 0)).toBeNull();
    expect(lightning.next!.at).toBeGreaterThan(now);
  });

  it('lets a strike finish once the rain stops, but strikes no more', () => {
    const lightning = newLightning();
    const ending: RainPhase = {
      kind: 'ending',
      since: 1700,
      from: { density: 70, alpha: 1, fade: 1 },
    };
    const strike = stepLightning(lightning, burst, 1000 + OPENING_MS[0], () => 0);
    expect(strike).not.toBeNull();
    expect(stepLightning(lightning, ending, 1700, () => 0)).toBe(strike);
    expect(stepLightning(lightning, ending, 1000 + OPENING_MS[0] + STRIKE_MS, () => 0)).toBeNull();
    expect(watch(ending, 2000, 60_000, 16, lightning)).toEqual([]);
  });

  it('gives no opening strikes to a view that opened in the rain', () => {
    const seen = watch(calm, 1000, 1000 + FADE_IN_MS + MIN_GAP_MS - 16);
    expect(seen).toEqual([]);
  });
});

describe('flashAlpha', () => {
  it('flickers twice and fades out', () => {
    expect(flashAlpha(-1)).toBe(0);
    expect(flashAlpha(0)).toBe(PEAK);
    expect(flashAlpha(HOLD_MS - 1)).toBe(PEAK);
    expect(flashAlpha(HOLD_MS + SINK_MS / 2)).toBeCloseTo((PEAK * (1 + DIP)) / 2);
    expect(flashAlpha(FLARE_AT_MS - 1)).toBeCloseTo(PEAK * DIP);
    expect(flashAlpha(FLARE_AT_MS)).toBe(PEAK * FLARE);
    expect(flashAlpha(FADE_AT_MS + FLASH_FADE_MS / 2)).toBeCloseTo((PEAK * FLARE) / 2);
    expect(flashAlpha(FADE_AT_MS + FLASH_FADE_MS)).toBe(0);
    expect(flashAlpha(STRIKE_MS)).toBe(0);
  });

  it('brightens only at the brightenings counted', () => {
    const rises: number[] = [];
    for (let elapsed = -5; elapsed <= STRIKE_MS + 5; elapsed++) {
      if (flashAlpha(elapsed) > flashAlpha(elapsed - 1) + 1e-9) rises.push(elapsed);
    }
    expect(rises).toEqual([...BRIGHTENINGS_MS]);
  });
});

describe('boltAlpha', () => {
  it('shows the bolt, then fades it quickly', () => {
    expect(boltAlpha(-1)).toBe(0);
    expect(boltAlpha(0)).toBe(1);
    expect(boltAlpha(BOLT_MS - 1)).toBe(1);
    expect(boltAlpha(BOLT_MS + BOLT_FADE_MS / 2)).toBeCloseTo(0.5);
    expect(boltAlpha(BOLT_MS + BOLT_FADE_MS)).toBe(0);
    expect(BOLT_MS + BOLT_FADE_MS).toBeLessThanOrEqual(STRIKE_MS);
  });
});

describe('makeBolt', () => {
  it('starts on its side, give or take a little', () => {
    expect(makeBolt('left', () => 0.5).share).toBeCloseTo(SIDE_SHARE.left);
    expect(makeBolt('right', () => 0.5).share).toBeCloseTo(SIDE_SHARE.right);
    expect(makeBolt('left', () => 0).share).toBeCloseTo(SIDE_SHARE.left - SIDE_JITTER);
  });

  it('goes from above the top edge down to about 60 % of the height', () => {
    for (const random of [() => 0, () => 0.999999, seeded(4), seeded(5)]) {
      const { main, branch } = makeBolt('left', random);
      expect(main.slice(0, 2)).toEqual([0, -BOLT_TOP]);
      const bottom = main.at(-1)!;
      expect(bottom).toBeGreaterThanOrEqual(BOLT_REACH * DRAFT_HEIGHT);
      expect(bottom).toBeLessThan(BOLT_REACH * DRAFT_HEIGHT + MAX_STEP);
      for (let index = 2; index < main.length; index += 2) {
        const down = main[index + 1] - main[index - 1];
        const side = main[index] - main[index - 2];
        expect(down).toBeGreaterThanOrEqual(MIN_STEP);
        expect(down).toBeLessThanOrEqual(MAX_STEP);
        expect(side).toBeGreaterThanOrEqual(-JITTER - LEAN);
        expect(side).toBeLessThanOrEqual(JITTER - LEAN);
      }
      expect(branch.slice(0, 2)).toEqual(main.slice(2 * BRANCH_FROM, 2 * BRANCH_FROM + 2));
      expect(branch.length).toBe(2 * (BRANCH_STEPS + 1));
      for (let index = 2; index < branch.length; index += 2) {
        expect(branch[index]).toBeGreaterThan(branch[index - 2]);
        expect(branch[index + 1]).toBeGreaterThan(branch[index - 1]);
      }
    }
  });

  it('takes its shape from the random source', () => {
    expect(makeBolt('right', seeded(9))).toEqual(makeBolt('right', seeded(9)));
    expect(makeBolt('right', seeded(9))).not.toEqual(makeBolt('right', seeded(10)));
    expect(makeBolt('left', cycle(0.5)).main.length).toBeGreaterThan(2 * BRANCH_FROM + 2);
  });
});
