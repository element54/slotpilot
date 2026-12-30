import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ANSWER_LIMIT_MS,
  REFUSAL_LIMIT_MS,
  StartWatch,
  STAY,
  afterStartUrl,
  shownAfterStart,
  type Heard,
} from './afterStart';

const presets = [
  { slug: 'hall', name: 'Hall' },
  { slug: 'tv wohnzimmer', name: 'Living room' },
];

describe('what shows after the start', () => {
  it('is the race page by default, and for a value nobody wrote', () => {
    for (const stored of [null, '', STAY, 'tv', 'view:', 'preset:', 'view:nowhere']) {
      expect(shownAfterStart(stored, presets), String(stored)).toBe(STAY);
      expect(afterStartUrl(stored, presets), String(stored)).toBeNull();
    }
  });

  it('is the race page for a race view, which was a choice before presets alone were', () => {
    for (const stored of ['view:slotpilot-tower', 'view:slotpilot-tv', 'view:layout-1']) {
      expect(shownAfterStart(stored, presets), stored).toBe(STAY);
      expect(afterStartUrl(stored, presets), stored).toBeNull();
    }
  });

  it('is a preset by its slug, whatever its name is now', () => {
    expect(afterStartUrl('preset:tv wohnzimmer', presets)).toBe('/preset/tv%20wohnzimmer');
    const renamed = [{ slug: 'hall', name: 'Clubhouse' }];
    expect(shownAfterStart('preset:hall', renamed)).toBe('preset:hall');
    expect(afterStartUrl('preset:hall', renamed)).toBe('/preset/hall');
  });

  it('is the race page again once the preset is deleted, or while none are loaded', () => {
    expect(shownAfterStart('preset:gone', presets)).toBe(STAY);
    expect(afterStartUrl('preset:gone', presets)).toBeNull();
    expect(shownAfterStart('preset:hall', [])).toBe(STAY);
  });
});

describe('a start this browser gave', () => {
  const lights = (counting: boolean) => ({ counting }) as never;
  const setup: Heard = {
    snapshot: { state: 'setup', start_lights: null },
    refusals: 3,
    connected: true,
  };
  const counting: Heard = { ...setup, snapshot: { state: 'setup', start_lights: lights(true) } };
  const running: Heard = { ...setup, snapshot: { state: 'running', start_lights: null } };
  const between: Heard = { ...setup, snapshot: { state: 'between_runs', start_lights: null } };
  const refused = (heard: Heard, times = 1): Heard => ({
    ...heard,
    refusals: setup.refusals + times,
  });

  let accepted: ReturnType<typeof vi.fn<() => void>>;
  let watch: StartWatch;
  beforeEach(() => {
    vi.useFakeTimers();
    accepted = vi.fn<() => void>();
    watch = new StartWatch(accepted);
  });
  afterEach(() => vi.useRealTimers());
  const later = () => vi.advanceTimersByTime(ANSWER_LIMIT_MS * 3);

  it('is accepted once the start lights count down, or the run runs', () => {
    for (const [before, begun] of [
      [setup, counting],
      [setup, running],
      [between, running],
    ]) {
      accepted.mockClear();
      watch.given(before);
      watch.follow(before);
      expect(accepted).not.toHaveBeenCalled();
      watch.follow(begun);
      vi.advanceTimersByTime(REFUSAL_LIMIT_MS);
      expect(accepted).toHaveBeenCalledTimes(1);
      // Once: not again for the run that goes on, nor for the next start.
      watch.follow(running);
      watch.follow(between);
      watch.follow(running);
      later();
      expect(accepted).toHaveBeenCalledTimes(1);
    }
  });

  it('is accepted also when the answer is slow, but not after the limit', () => {
    watch.given(setup);
    vi.advanceTimersByTime(ANSWER_LIMIT_MS - 1);
    watch.follow(counting);
    vi.advanceTimersByTime(REFUSAL_LIMIT_MS);
    expect(accepted).toHaveBeenCalledTimes(1);

    accepted.mockClear();
    watch.given(setup);
    vi.advanceTimersByTime(ANSWER_LIMIT_MS);
    // Someone else's start, long after.
    watch.follow(counting);
    later();
    expect(accepted).not.toHaveBeenCalled();
  });

  it('that is refused leads nowhere, nor does a later start of someone else', () => {
    watch.given(setup);
    watch.follow(refused(setup));
    watch.follow(refused(counting));
    later();
    expect(accepted).not.toHaveBeenCalled();
  });

  it('that is refused because someone else started a moment before leads nowhere', () => {
    // Their start shows first, the refusal of this one comes behind it.
    watch.given(setup);
    watch.follow(counting);
    vi.advanceTimersByTime(REFUSAL_LIMIT_MS - 1);
    watch.follow(refused(counting));
    later();
    expect(accepted).not.toHaveBeenCalled();
  });

  it('given twice before the answer is accepted when only the second is refused', () => {
    watch.given(setup);
    watch.given(setup);
    watch.follow(counting);
    watch.follow(refused(counting));
    vi.advanceTimersByTime(REFUSAL_LIMIT_MS);
    expect(accepted).toHaveBeenCalledTimes(1);

    accepted.mockClear();
    watch.given(setup);
    watch.given(setup);
    watch.follow(counting);
    watch.follow(refused(counting, 2));
    later();
    expect(accepted).not.toHaveBeenCalled();
  });

  it('that is called off at once leads nowhere', () => {
    watch.given(setup);
    watch.follow(counting);
    watch.follow(setup);
    later();
    watch.follow(counting);
    later();
    expect(accepted).not.toHaveBeenCalled();
  });

  it('that never went out, or whose connection is lost, leads nowhere', () => {
    watch.given({ ...setup, connected: false });
    watch.follow(counting);
    later();
    watch.given(setup);
    watch.follow({ ...setup, connected: false });
    watch.follow(counting);
    later();
    expect(accepted).not.toHaveBeenCalled();
  });

  it('while a run is under way already is no start', () => {
    watch.given(counting);
    watch.follow(counting);
    later();
    expect(accepted).not.toHaveBeenCalled();
  });

  it('is forgotten when the race page is left', () => {
    watch.given(setup);
    watch.follow(counting);
    watch.forget();
    later();
    expect(accepted).not.toHaveBeenCalled();
  });

  it('that someone else gave leads nowhere', () => {
    watch.follow(setup);
    watch.follow(counting);
    watch.follow(running);
    later();
    expect(accepted).not.toHaveBeenCalled();
  });
});
