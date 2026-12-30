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

  it('holds one once a result was left, as its button was where Start is now', () => {
    const hold = new StartHold();
    for (const state of ['running', 'over'] as const) hold.follow(state);
    expect(hold.held).toBe(false);
    hold.follow('setup');
    expect(hold.held).toBe(true);
    vi.advanceTimersByTime(START_HOLD_MS);
    expect(hold.held).toBe(false);
    // Restarted, nothing is held.
    for (const state of ['over', 'running'] as const) hold.follow(state);
    expect(hold.held).toBe(false);
  });

  it('holds none after a heat without them, nor when the race is first seen', () => {
    const hold = new StartHold();
    hold.follow('between_runs');
    hold.follow('running');
    hold.follow('between_runs');
    expect(hold.held).toBe(false);
  });

  it('holds one once a heat was ended, thrown away or begun anew by a command given here', () => {
    for (const [command, state] of [
      ['end_run', 'between_runs'],
      ['discard_heat', 'between_runs'],
      ['discard', 'setup'],
      ['restart', 'setup'],
    ] as const) {
      const hold = new StartHold();
      hold.follow('running');
      hold.gave(command);
      expect(hold.held, command).toBe(false);
      hold.follow('running');
      expect(hold.held, command).toBe(false);
      hold.follow(state);
      expect(hold.held, command).toBe(true);
      vi.advanceTimersByTime(START_HOLD_MS);
      expect(hold.held, command).toBe(false);
    }
  });

  it('holds none after other commands, nor for a command of a run before', () => {
    const hold = new StartHold();
    hold.follow('running');
    hold.gave('pause');
    hold.follow('paused');
    hold.follow('between_runs');
    expect(hold.held).toBe(false);
    hold.gave('discard');
    hold.follow('running');
    hold.follow('between_runs');
    expect(hold.held).toBe(false);
  });

  it('holds one when asked to, as after the Enter that noted the positions', () => {
    const hold = new StartHold();
    hold.follow('between_runs');
    hold.hold();
    hold.follow('between_runs');
    expect(hold.held).toBe(true);
    vi.advanceTimersByTime(START_HOLD_MS);
    expect(hold.held).toBe(false);
  });
});
