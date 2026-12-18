import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ALARM_REPEAT_MS,
  alarmAudible,
  ConnectionAlarm,
  type AlarmState,
  WARN_AFTER_MS,
  warnsOfLostConnection,
} from './connectionAlarm';

/** An alarm whose signals the tests count, with the connection up, armed
 * and audible unless `state` says otherwise. */
function makeAlarm(state: Partial<AlarmState> = {}) {
  const signals = { show: vi.fn(), alarm: vi.fn(), restored: vi.fn() };
  let current: AlarmState = {
    watching: true,
    connected: true,
    armed: true,
    audible: true,
    ...state,
  };
  const alarm = new ConnectionAlarm(signals, current);
  const set = (change: Partial<AlarmState>) => {
    current = { ...current, ...change };
    alarm.update(current);
  };
  /** Whether the warning shows, as the last call of `show` said. */
  const shown = () => signals.show.mock.calls.at(-1)?.[0] ?? false;
  return { alarm, signals, set, shown };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe('ConnectionAlarm', () => {
  it('warns once the connection has been gone for a while, and sounds at once', () => {
    const { signals, set, shown } = makeAlarm();
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS - 1);
    expect(shown()).toBe(false);
    expect(signals.alarm).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(shown()).toBe(true);
    expect(signals.alarm).toHaveBeenCalledTimes(1);
  });

  it('ignores a short gap, such as a new socket after a login', () => {
    const { signals, set } = makeAlarm();
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS - 100);
    set({ connected: true });
    vi.advanceTimersByTime(10 * WARN_AFTER_MS);
    expect(signals.show).not.toHaveBeenCalledWith(true);
    expect(signals.alarm).not.toHaveBeenCalled();
    expect(signals.restored).not.toHaveBeenCalled();
  });

  it('counts the gap anew each time the connection goes', () => {
    const { signals, set } = makeAlarm();
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS - 100);
    set({ connected: true });
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS - 100);
    expect(signals.alarm).not.toHaveBeenCalled();
    vi.advanceTimersByTime(100);
    expect(signals.alarm).toHaveBeenCalledTimes(1);
  });

  it('is not started again by every update while the connection stays gone', () => {
    const { signals, set } = makeAlarm();
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS - 100);
    // Something else changes, e.g. the race's state from a kept snapshot.
    set({ connected: false });
    vi.advanceTimersByTime(100);
    expect(signals.alarm).toHaveBeenCalledTimes(1);
  });

  it('sounds again every few seconds until the connection is back', () => {
    const { signals, set, shown } = makeAlarm();
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS);
    vi.advanceTimersByTime(ALARM_REPEAT_MS - 1);
    expect(signals.alarm).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(1);
    expect(signals.alarm).toHaveBeenCalledTimes(2);
    vi.advanceTimersByTime(2 * ALARM_REPEAT_MS);
    expect(signals.alarm).toHaveBeenCalledTimes(4);

    set({ connected: true });
    expect(shown()).toBe(false);
    expect(signals.restored).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(10 * ALARM_REPEAT_MS);
    expect(signals.alarm).toHaveBeenCalledTimes(4);
    expect(signals.restored).toHaveBeenCalledTimes(1);
  });

  it('only shows the warning until armed, and sounds as soon as it is', () => {
    const { signals, set, shown } = makeAlarm({ armed: false });
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS + 3 * ALARM_REPEAT_MS);
    expect(shown()).toBe(true);
    expect(signals.alarm).not.toHaveBeenCalled();

    set({ armed: true });
    expect(signals.alarm).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(ALARM_REPEAT_MS);
    expect(signals.alarm).toHaveBeenCalledTimes(2);
  });

  it('only shows the warning while it is not to be heard, and is silent when it ends', () => {
    const { signals, set, shown } = makeAlarm({ audible: false });
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS + 3 * ALARM_REPEAT_MS);
    expect(shown()).toBe(true);
    expect(signals.alarm).not.toHaveBeenCalled();

    set({ connected: true });
    expect(shown()).toBe(false);
    expect(signals.restored).not.toHaveBeenCalled();
  });

  it('stops sounding when it is no longer to be heard, and starts again when it is', () => {
    const { signals, set, shown } = makeAlarm();
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS);
    expect(signals.alarm).toHaveBeenCalledTimes(1);

    set({ audible: false });
    vi.advanceTimersByTime(3 * ALARM_REPEAT_MS);
    expect(signals.alarm).toHaveBeenCalledTimes(1);
    expect(shown()).toBe(true);

    set({ audible: true });
    expect(signals.alarm).toHaveBeenCalledTimes(2);
    vi.advanceTimersByTime(ALARM_REPEAT_MS);
    expect(signals.alarm).toHaveBeenCalledTimes(3);

    // It sounded during this loss, so its end is heard too.
    set({ connected: true });
    expect(signals.restored).toHaveBeenCalledTimes(1);
  });

  it('counts the time without a connection from the start when it never had one', () => {
    const { signals, shown } = makeAlarm({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS);
    expect(shown()).toBe(true);
    expect(signals.alarm).toHaveBeenCalledTimes(1);
  });

  it('says nothing for a page that does not watch, and forgets quietly when it stops', () => {
    const { signals, set, shown } = makeAlarm({ watching: false, connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS + ALARM_REPEAT_MS);
    expect(signals.show).not.toHaveBeenCalledWith(true);
    expect(signals.alarm).not.toHaveBeenCalled();

    // Now it watches, e.g. after switching to the chaos button: the gap
    // counts from here.
    set({ watching: true });
    vi.advanceTimersByTime(WARN_AFTER_MS - 1);
    expect(shown()).toBe(false);
    vi.advanceTimersByTime(1);
    expect(shown()).toBe(true);
    expect(signals.alarm).toHaveBeenCalledTimes(1);

    set({ watching: false });
    expect(shown()).toBe(false);
    expect(signals.restored).not.toHaveBeenCalled();
    vi.advanceTimersByTime(3 * ALARM_REPEAT_MS);
    expect(signals.alarm).toHaveBeenCalledTimes(1);
  });

  it('stops everything when the page goes', () => {
    const { alarm, signals, set } = makeAlarm();
    set({ connected: false });
    vi.advanceTimersByTime(WARN_AFTER_MS);
    alarm.stop();
    vi.advanceTimersByTime(3 * ALARM_REPEAT_MS);
    expect(signals.alarm).toHaveBeenCalledTimes(1);
  });
});

describe('warnsOfLostConnection', () => {
  it('watches the connection on the chaos button and the phone view only', () => {
    expect(warnsOfLostConnection('slotpilot-chaos')).toBe(true);
    expect(warnsOfLostConnection('slotpilot-phone')).toBe(true);
    expect(warnsOfLostConnection('slotpilot-tv')).toBe(false);
    expect(warnsOfLostConnection('slotpilot-bracket')).toBe(false);
  });
});

describe('alarmAudible', () => {
  const race = (state: 'setup' | 'running' | 'paused' | 'between_runs' | 'over', red = 0) => ({
    state,
    start_lights: red > 0 ? ({ red, counting: true } as never) : null,
  });

  it('sounds on the chaos button whatever the race does', () => {
    for (const state of ['setup', 'running', 'paused', 'between_runs', 'over'] as const) {
      expect(alarmAudible('slotpilot-chaos', race(state))).toBe(true);
    }
    expect(alarmAudible('slotpilot-chaos', null)).toBe(true);
  });

  it('sounds on the phone view only while a run is under way', () => {
    expect(alarmAudible('slotpilot-phone', race('running'))).toBe(true);
    expect(alarmAudible('slotpilot-phone', race('paused'))).toBe(true);
    expect(alarmAudible('slotpilot-phone', race('setup', 3))).toBe(true);
    expect(alarmAudible('slotpilot-phone', race('between_runs', 2))).toBe(true);

    expect(alarmAudible('slotpilot-phone', race('setup'))).toBe(false);
    expect(alarmAudible('slotpilot-phone', race('between_runs'))).toBe(false);
    expect(alarmAudible('slotpilot-phone', race('over'))).toBe(false);
    expect(alarmAudible('slotpilot-phone', null)).toBe(false);
  });

  it('never sounds on the other designs', () => {
    expect(alarmAudible('slotpilot-tv', race('running'))).toBe(false);
  });
});
