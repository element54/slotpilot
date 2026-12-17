import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { chaosButton, lockCommands } from './chaos';

describe('chaosButton', () => {
  it('calls chaos while something runs or the start lights count down', () => {
    expect(chaosButton('running', false, [])).toEqual({ status: 'status.running', active: true });
    expect(chaosButton('setup', true, [])).toEqual({ status: 'lights.label', active: true });
  });

  it('says why nothing can be called otherwise', () => {
    expect(chaosButton('setup', false, [])).toEqual({ status: 'status.setup', active: false });
    expect(chaosButton('paused', false, [])).toEqual({ status: 'status.paused', active: false });
    expect(chaosButton('over', false, [])).toEqual({ status: 'status.over', active: false });
    expect(chaosButton('between_runs', false, [])).toEqual({
      status: 'status.between_runs',
      active: false,
    });
  });

  it('calls nothing during a replay, whatever it shows', () => {
    for (const state of ['running', 'paused', 'setup'] as const) {
      expect(chaosButton(state, true, [], true)).toEqual({
        status: 'replay.badge',
        active: false,
      });
    }
  });

  it('calls nothing while the connection is lost, whatever the race does', () => {
    expect(chaosButton('running', false, [], false, true)).toEqual({
      status: 'status.running',
      active: false,
    });
    expect(chaosButton('setup', true, [], false, true)).toEqual({
      status: 'lights.label',
      active: false,
    });
  });

  it('says when a chaos switch holds the race', () => {
    expect(chaosButton('paused', false, [null])).toEqual({
      status: 'chaos_view.switch_on',
      active: false,
    });
  });
});

describe('lockCommands', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('unlocks once, 3 seconds after the buttons appeared', () => {
    const unlock = vi.fn();
    lockCommands(unlock);
    vi.advanceTimersByTime(2_999);
    expect(unlock).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(unlock).toHaveBeenCalledTimes(1);
  });

  it('is forgotten with the buttons', () => {
    const unlock = vi.fn();
    const forget = lockCommands(unlock);
    forget();
    vi.advanceTimersByTime(10_000);
    expect(unlock).not.toHaveBeenCalled();
  });
});
