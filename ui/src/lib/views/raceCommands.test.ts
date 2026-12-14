import { describe, expect, it } from 'vitest';
import type { Snapshot } from '../protocol';
import { keyCommand, showsRaceCommands } from './raceCommands';
import { designs } from './route';

const snapshot = (state: string, red = 0) =>
  ({
    kind: 'race',
    state,
    meeting: null,
    start_lights: red > 0 ? { red, green: false, yellow: false } : null,
    chaos_switches: [],
    track: { lanes: [] },
  }) as unknown as Snapshot;

describe('showsRaceCommands', () => {
  it('shows them to race control while the race does not run', () => {
    for (const state of ['setup', 'paused', 'between_runs', 'over']) {
      expect(showsRaceCommands('tv', snapshot(state), 'race_control')).toBe(true);
      expect(showsRaceCommands('tv', snapshot(state), 'admin')).toBe(true);
      expect(showsRaceCommands('tv', snapshot(state), null)).toBe(false);
    }
    expect(showsRaceCommands('tv', snapshot('running'), 'race_control')).toBe(false);
  });

  it('shows them during the countdown, to call it off', () => {
    expect(showsRaceCommands('tv', snapshot('setup', 2), 'race_control')).toBe(true);
  });

  it('leaves the chaos button alone', () => {
    const shown = designs.filter((design) => showsRaceCommands(design, snapshot('setup'), 'admin'));
    expect(shown).toEqual(designs.filter((design) => design !== 'chaos'));
  });

  it('leaves the phone its own buttons', () => {
    expect(showsRaceCommands('phone', snapshot('setup'), 'admin')).toBe(true);
    expect(showsRaceCommands('phone', snapshot('setup', 1), 'admin')).toBe(false);
    expect(showsRaceCommands('phone', snapshot('paused'), 'admin')).toBe(false);
    expect(showsRaceCommands('phone', snapshot('over'), 'admin')).toBe(true);
  });
});

describe('keyCommand', () => {
  const none = { asking: false, recovery: false };
  const press = (key: string, state: string, waiting = none, role: 'admin' | null = 'admin') =>
    keyCommand(key, 'tv', snapshot(state), [], role, waiting);

  it('starts, pauses and resumes as on the race page, also during a run', () => {
    expect(press('Enter', 'setup')).toBe('start');
    expect(press(' ', 'running')).toBe('pause');
    expect(press('Escape', 'running')).toBe('pause');
    expect(press(' ', 'paused')).toBe('resume');
  });

  it('does nothing without race control, on the chaos button or for other keys', () => {
    expect(press('Enter', 'setup', none, null)).toBeNull();
    expect(keyCommand(' ', 'chaos', snapshot('running'), [], 'admin', none)).toBeNull();
    expect(press('?', 'setup')).toBeNull();
    expect(press('a', 'running')).toBeNull();
  });

  it('is held back by chaos switches', () => {
    const held = { ...snapshot('setup'), chaos_switches: [null] } as Snapshot;
    expect(keyCommand('Enter', 'tv', held, [], 'admin', none)).toBeNull();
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
