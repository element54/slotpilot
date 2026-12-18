import { describe, expect, it } from 'vitest';
import type { Snapshot } from '../protocol';
import { keyCommand, showsRaceCommands } from './raceCommands';
import { viewEntries } from './directory';

const snapshot = (state: string, red = 0) =>
  ({
    kind: 'race',
    state,
    meeting: null,
    start_lights: red > 0 ? { red, counting: true, green: false, yellow: false } : null,
    chaos_switches: [],
    sensor_bounce: [],
    track: { lanes: [] },
  }) as unknown as Snapshot;

describe('showsRaceCommands', () => {
  it('shows them to race control while the race does not run', () => {
    for (const state of ['setup', 'paused', 'between_runs', 'over']) {
      expect(showsRaceCommands('slotpilot-tv', snapshot(state), 'race_control')).toBe(true);
      expect(showsRaceCommands('slotpilot-tv', snapshot(state), 'admin')).toBe(true);
      expect(showsRaceCommands('slotpilot-tv', snapshot(state), null)).toBe(false);
    }
    expect(showsRaceCommands('slotpilot-tv', snapshot('running'), 'race_control')).toBe(false);
  });

  it('shows them during the countdown, to call it off', () => {
    expect(showsRaceCommands('slotpilot-tv', snapshot('setup', 2), 'race_control')).toBe(true);
  });

  it('shows them on every design before the start', () => {
    const ids = viewEntries().map((entry) => entry.id);
    const shown = ids.filter((id) => showsRaceCommands(id, snapshot('setup'), 'admin'));
    expect(shown).toEqual(ids);
  });

  it('shows them in place of the chaos button while nothing runs', () => {
    for (const state of ['setup', 'paused', 'between_runs', 'over']) {
      expect(showsRaceCommands('slotpilot-chaos', snapshot(state), 'race_control')).toBe(true);
      expect(showsRaceCommands('slotpilot-chaos', snapshot(state), 'admin')).toBe(true);
      expect(showsRaceCommands('slotpilot-chaos', snapshot(state), null)).toBe(false);
    }
  });

  it('leaves the chaos button during a run and every countdown', () => {
    expect(showsRaceCommands('slotpilot-chaos', snapshot('running'), 'admin')).toBe(false);
    for (const state of ['setup', 'paused', 'between_runs']) {
      expect(showsRaceCommands('slotpilot-chaos', snapshot(state, 2), 'admin')).toBe(false);
    }
  });

  it('waits on the chaos button for the chaos switches, on other designs not', () => {
    for (const chaos_switches of [[null], [0]]) {
      const held = { ...snapshot('paused'), chaos_switches } as Snapshot;
      expect(showsRaceCommands('slotpilot-chaos', held, 'admin')).toBe(false);
      expect(showsRaceCommands('slotpilot-tv', held, 'admin')).toBe(true);
    }
  });

  it('leaves the phone its own buttons', () => {
    expect(showsRaceCommands('slotpilot-phone', snapshot('setup'), 'admin')).toBe(true);
    expect(showsRaceCommands('slotpilot-phone', snapshot('setup', 1), 'admin')).toBe(false);
    expect(showsRaceCommands('slotpilot-phone', snapshot('paused'), 'admin')).toBe(false);
    expect(showsRaceCommands('slotpilot-phone', snapshot('over'), 'admin')).toBe(true);
  });
});

describe('keyCommand', () => {
  const none = { asking: false, recovery: false };
  const press = (key: string, state: string, waiting = none, role: 'admin' | null = 'admin') =>
    keyCommand(key, 'slotpilot-tv', snapshot(state), [], role, waiting);

  it('starts, pauses and resumes as on the race page, also during a run', () => {
    expect(press('Enter', 'setup')).toBe('start');
    expect(press(' ', 'running')).toBe('pause');
    expect(press('Escape', 'running')).toBe('pause');
    expect(press(' ', 'paused')).toBe('resume');
  });

  it('does nothing without race control, on the chaos button or for other keys', () => {
    expect(press('Enter', 'setup', none, null)).toBeNull();
    expect(keyCommand(' ', 'slotpilot-chaos', snapshot('running'), [], 'admin', none)).toBeNull();
    expect(keyCommand('Enter', 'slotpilot-chaos', snapshot('setup'), [], 'admin', none)).toBeNull();
    expect(press('?', 'setup')).toBeNull();
    expect(press('a', 'running')).toBeNull();
  });

  it('is held back by chaos switches', () => {
    const held = { ...snapshot('setup'), chaos_switches: [null] } as Snapshot;
    expect(keyCommand('Enter', 'slotpilot-tv', held, [], 'admin', none)).toBeNull();
  });

  it('only pauses while the display asks about sound or a run waits to be recovered', () => {
    for (const waiting of [
      { asking: true, recovery: false },
      { asking: false, recovery: true },
    ]) {
      expect(press('Enter', 'setup', waiting)).toBeNull();
      expect(press(' ', 'paused', waiting)).toBeNull();
      expect(press(' ', 'running', waiting)).toBe('pause');
    }
  });
});
