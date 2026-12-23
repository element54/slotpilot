import { describe, expect, it } from 'vitest';
import {
  BURST,
  BURST_MS,
  CALM,
  DRIFT,
  EASE_MS,
  FADE_IN_MS,
  FADE_OUT_MS,
  MAX_FALL_MS,
  MAX_LENGTH,
  MIN_FALL_MS,
  MIN_LENGTH,
  forgetRain,
  hasRainEffect,
  makeStreaks,
  newRain,
  observeRain,
  rainField,
  rainLook,
  streakCount,
  streakTop,
  type Rain,
} from './rain';

/** The rain after the weather was seen as each of `seen`, in turn. */
function follow(...seen: [boolean | null, number][]): Rain {
  return seen.reduce((rain, [raining, at]) => observeRain(rain, raining, at), newRain());
}

describe('hasRainEffect', () => {
  it('rains over every design with lanes but the phone and the tower', () => {
    for (const design of [
      'slotpilot-tv',
      'slotpilot-cockpit',
      'slotpilot-columns',
      'slotpilot-sport',
      'slotpilot-chrono',
      'slotpilot-vintage',
      'slotpilot-boards',
    ] as const) {
      expect(hasRainEffect(design)).toBe(true);
    }
    for (const design of [
      'slotpilot-tower',
      'slotpilot-phone',
      'slotpilot-chaos',
      'slotpilot-bracket',
    ] as const) {
      expect(hasRainEffect(design)).toBe(false);
    }
  });
});

describe('observeRain', () => {
  it('draws nothing while it is dry', () => {
    const rain = follow([false, 0], [false, 1000]);
    expect(rain.phase).toEqual({ kind: 'dry' });
    expect(rainLook(rain.phase, 1000)).toBeNull();
  });

  it('bursts when the rain begins while the view is open', () => {
    const rain = follow([false, 0], [true, 1000]);
    expect(rain.phase).toEqual({ kind: 'rain', since: 1000, burst: true, from: 0 });
  });

  it('fades in calm, without a burst, when it already rains as the view opens', () => {
    const rain = follow([true, 1000]);
    expect(rain.phase).toEqual({ kind: 'rain', since: 1000, burst: false, from: 0 });
    expect(rainLook(rain.phase, 1000)).toEqual({ ...CALM, fade: 0 });
    expect(rainLook(rain.phase, 1000 + FADE_IN_MS / 2)?.fade).toBeCloseTo(0.5);
    expect(rainLook(rain.phase, 1000 + FADE_IN_MS)).toEqual({ ...CALM, fade: 1 });
  });

  it('takes the weather after a lost connection as new, without a burst', () => {
    const rain = follow([false, 0], [null, 500], [true, 1000]);
    expect(rain.phase).toMatchObject({ kind: 'rain', burst: false });
  });

  it('takes a jump of a replay into the rain as rain already falling', () => {
    const dry = follow([false, 0]);
    const jumped = observeRain(forgetRain(dry), true, 1000);
    expect(jumped.phase).toEqual({ kind: 'rain', since: 1000, burst: false, from: 0 });
    // Playing on into the rain bursts as live.
    expect(observeRain(dry, true, 1000).phase).toMatchObject({ burst: true });
  });

  it('keeps the rain going over a jump within it, and fades it out after one out of it', () => {
    const raining = follow([false, 0], [true, 1000]);
    expect(observeRain(forgetRain(raining), true, 5000).phase).toEqual(raining.phase);
    expect(observeRain(forgetRain(raining), false, 5000).phase).toMatchObject({
      kind: 'ending',
      since: 5000,
    });
    expect(forgetRain(newRain())).toEqual(newRain());
  });

  it('keeps the rain going through a lost connection', () => {
    const before = follow([false, 0], [true, 1000]);
    const after = follow([false, 0], [true, 1000], [null, 2000], [true, 3000]);
    expect(after.phase).toEqual(before.phase);
    expect(after.known).toBe(true);
  });

  it('changes nothing on screen while the weather is not known', () => {
    const rain = follow([false, 0], [true, 1000], [null, 2000]);
    expect(rain.phase).toMatchObject({ kind: 'rain', since: 1000 });
    expect(rain.known).toBe(false);
  });

  it('stays in the rain while it rains', () => {
    const rain = follow([false, 0], [true, 1000], [true, 5000], [true, 20000]);
    expect(rain.phase).toMatchObject({ kind: 'rain', since: 1000, burst: true });
  });

  it('fades out when the rain stops', () => {
    const rain = follow([true, 0], [true, 10_000], [false, 20_000]);
    expect(rain.phase).toEqual({
      kind: 'ending',
      since: 20_000,
      from: { ...CALM, fade: 1 },
    });
    expect(rainLook(rain.phase, 20_000)).toEqual({ ...CALM, fade: 1 });
    expect(rainLook(rain.phase, 20_000 + FADE_OUT_MS / 2)?.fade).toBeCloseTo(0.5);
    expect(rainLook(rain.phase, 20_000 + FADE_OUT_MS)).toBeNull();
  });

  it('stops while fading in from where it had got', () => {
    const rain = follow([true, 0], [false, FADE_IN_MS / 2]);
    expect(rain.phase).toMatchObject({ kind: 'ending', from: { fade: 0.5 } });
    expect(rainLook(rain.phase, FADE_IN_MS / 2 + FADE_OUT_MS / 2)?.fade).toBeCloseTo(0.25);
  });

  it('bursts again from where the fading out had got when it rains again', () => {
    const rain = follow([true, 0], [false, 10_000], [true, 10_000 + FADE_OUT_MS / 4]);
    expect(rain.phase).toMatchObject({ kind: 'rain', burst: true });
    if (rain.phase.kind !== 'rain') throw new Error('rain');
    expect(rain.phase.from).toBeCloseTo(0.75);
  });

  it('stays dry when dry weather follows dry weather', () => {
    const rain = follow([true, 0], [false, 1000], [false, 2000]);
    expect(rain.phase).toMatchObject({ kind: 'ending', since: 1000 });
  });
});

describe('rainLook', () => {
  const burst = { kind: 'rain', since: 0, burst: true, from: 0 } as const;

  it('comes up quickly into the burst and holds it', () => {
    expect(rainLook(burst, 0)).toEqual({ ...BURST, fade: 0 });
    expect(rainLook(burst, 1000)).toEqual({ ...BURST, fade: 1 });
    expect(rainLook(burst, BURST_MS)).toEqual({ ...BURST, fade: 1 });
  });

  it('eases from the burst into the calm rain', () => {
    const middle = rainLook(burst, BURST_MS + EASE_MS / 2);
    expect(middle?.density).toBeCloseTo((BURST.density + CALM.density) / 2);
    expect(middle?.alpha).toBeCloseTo((BURST.alpha + CALM.alpha) / 2);
    const quarter = rainLook(burst, BURST_MS + EASE_MS / 4);
    expect(quarter!.density).toBeGreaterThan(middle!.density);
    expect(rainLook(burst, BURST_MS + EASE_MS)).toEqual({ ...CALM, fade: 1 });
    expect(rainLook(burst, 600_000)).toEqual({ ...CALM, fade: 1 });
  });
});

describe('rainField', () => {
  it('measures the draft as it is', () => {
    const field = rainField(1280, 720);
    expect(field.unit).toBe(1);
    expect(Math.tan(field.angle)).toBeCloseTo(DRIFT);
    expect(streakCount(BURST.density, field)).toBe(Math.round(BURST.density * field.coverage));
  });

  it('covers the whole screen in the turned frame', () => {
    const field = rainField(1280, 720);
    // Every corner of the screen lies within the field.
    for (const [x, y] of [
      [0, 0],
      [1280, 0],
      [0, 720],
      [1280, 720],
    ]) {
      const u = x * field.cos + y * field.sin;
      const v = y * field.cos - x * field.sin;
      expect(u).toBeGreaterThanOrEqual(-1e-9);
      expect(u).toBeLessThanOrEqual(field.uSpan + 1e-9);
      expect(v).toBeGreaterThanOrEqual(field.vStart - 1e-9);
      expect(v).toBeLessThanOrEqual(field.vStart + field.vSpan + 1e-9);
    }
    expect(field.coverage).toBeGreaterThan(1);
  });

  it('scales the sizes with the height and keeps the count on every screen of a shape', () => {
    const draft = rainField(1280, 720);
    const full = rainField(1920, 1080);
    const uhd = rainField(3840, 2160);
    expect(full.unit).toBe(1.5);
    expect(uhd.unit).toBe(3);
    expect(streakCount(CALM.density, full)).toBe(streakCount(CALM.density, draft));
    expect(streakCount(CALM.density, uhd)).toBe(streakCount(CALM.density, draft));
  });

  it('gives a wider screen more streaks, as it has more room', () => {
    const draft = rainField(1280, 720);
    const wide = rainField(2560, 720);
    expect(streakCount(CALM.density, wide)).toBeGreaterThan(1.8 * streakCount(CALM.density, draft));
  });

  it('has no streaks without a screen', () => {
    expect(streakCount(BURST.density, rainField(0, 0))).toBe(0);
  });
});

describe('makeStreaks', () => {
  it('spreads the streaks by the random source given', () => {
    const low = makeStreaks(2, () => 0);
    expect(low).toEqual([
      { u: 0, offset: 0, fallMs: MIN_FALL_MS, length: MIN_LENGTH },
      { u: 0, offset: 0, fallMs: MIN_FALL_MS, length: MIN_LENGTH },
    ]);
    const [high] = makeStreaks(1, () => 0.999999);
    expect(high.fallMs).toBeCloseTo(MAX_FALL_MS, 2);
    expect(high.length).toBeCloseTo(MAX_LENGTH, 3);
  });
});

describe('streakTop', () => {
  const field = rainField(1280, 720);
  const streak = { u: 0.5, offset: 0, fallMs: 800, length: 20 };

  it('enters above the field and falls the screen height in its fall time', () => {
    expect(streakTop(streak, field, 0)).toBeCloseTo(field.vStart - 20);
    expect(streakTop(streak, field, 800) - streakTop(streak, field, 0)).toBeCloseTo(720);
  });

  it('starts again once it left the field, endlessly', () => {
    const travel = field.vSpan + 20;
    const period = (800 * travel) / 720;
    expect(streakTop(streak, field, period)).toBeCloseTo(streakTop(streak, field, 0));
    expect(streakTop(streak, field, 3.25 * period)).toBeCloseTo(
      streakTop(streak, field, 0.25 * period),
    );
    for (const now of [0, 100, 1234, 99_999]) {
      const top = streakTop(streak, field, now);
      expect(top).toBeGreaterThanOrEqual(field.vStart - 20);
      expect(top).toBeLessThan(field.vStart + field.vSpan);
    }
  });

  it('starts each streak at its own point of the fall', () => {
    const later = { ...streak, offset: 0.5 };
    expect(streakTop(later, field, 0)).toBeCloseTo(field.vStart - 20 + (field.vSpan + 20) / 2);
  });

  it('falls as fast in draft pixels on every screen', () => {
    const full = rainField(1920, 1080);
    expect(streakTop(streak, full, 400) - streakTop(streak, full, 0)).toBeCloseTo(1080 / 2);
  });
});
