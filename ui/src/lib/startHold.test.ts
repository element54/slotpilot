import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { START_HOLD_MS, StartHold } from './startHold.svelte';

describe('StartHold', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('holds a start for a moment once the metre laps are in', () => {
    const hold = new StartHold();
    for (const state of ['running', 'metre_laps', 'metre_laps'] as const) hold.follow(state);
    expect(hold.held).toBe(false);
    hold.follow('between_runs');
    expect(hold.held).toBe(true);
    vi.advanceTimersByTime(START_HOLD_MS - 1);
    hold.follow('between_runs');
    expect(hold.held).toBe(true);
    vi.advanceTimersByTime(1);
    expect(hold.held).toBe(false);
  });

  it('holds none after a heat without them, nor when the race is first seen', () => {
    const hold = new StartHold();
    hold.follow('between_runs');
    hold.follow('running');
    hold.follow('between_runs');
    expect(hold.held).toBe(false);
  });
});
