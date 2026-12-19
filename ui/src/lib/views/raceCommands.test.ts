import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { LayoutDetail } from '../api';
import { starterLayout } from '../blockLayouts/format';
import type { Snapshot } from '../protocol';
import { keyCommand, showsRaceCommands } from './raceCommands';
import { registerPackageEntries, viewEntries, viewEntry } from './directory';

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

/** A layout of a package whose one variant has `blocks` besides the
 * starter's, as `GET /api/views` gives it. */
function layoutWith(id: string, blocks: string[]): LayoutDetail {
  const starter = starterLayout().variants.wide;
  const wide = {
    ...starter,
    blocks: [...starter.blocks, ...blocks.map((block) => ({ block, x: 0, y: 0, w: 1, h: 1 }))],
  };
  return {
    id,
    name: id,
    version: '1.0.0',
    enabled: true,
    layout: { variants: { wide } },
    files: {},
  } as LayoutDetail;
}

describe('race commands on a layout with blocks of commands', () => {
  beforeEach(() =>
    registerPackageEntries({
      layouts: [
        layoutWith('bar', ['race-control']),
        layoutWith('marshal', ['chaos-button']),
        layoutWith('driver', ['phone']),
      ],
    }),
  );
  afterEach(() => registerPackageEntries({ layouts: [] }));

  it('takes the place of the commands from the blocks it has', () => {
    expect(viewEntry('bar')?.controls).toBe('block');
    expect(viewEntry('marshal')?.controls).toBe('chaos');
    expect(viewEntry('driver')?.controls).toBe('phone');
  });

  it("shows race control's buttons in their block at any time, only with its login", () => {
    for (const state of ['setup', 'running', 'paused', 'between_runs', 'over']) {
      expect(showsRaceCommands('bar', snapshot(state), 'race_control'), state).toBe(true);
      expect(showsRaceCommands('bar', snapshot(state), 'admin'), state).toBe(true);
      expect(showsRaceCommands('bar', snapshot(state), null), state).toBe(false);
    }
    expect(showsRaceCommands('bar', snapshot('setup', 2), 'admin')).toBe(true);
  });

  it('shows them as the chaos button and the phone do', () => {
    expect(showsRaceCommands('marshal', snapshot('setup'), 'admin')).toBe(true);
    expect(showsRaceCommands('marshal', snapshot('running'), 'admin')).toBe(false);
    expect(showsRaceCommands('marshal', snapshot('setup', 2), 'admin')).toBe(false);
    expect(showsRaceCommands('driver', snapshot('setup'), 'admin')).toBe(true);
    expect(showsRaceCommands('driver', snapshot('paused'), 'admin')).toBe(false);
  });

  it('takes the keys of race control, but not with the chaos button', () => {
    const none = { asking: false, recovery: false };
    expect(keyCommand('Enter', 'bar', snapshot('setup'), [], 'admin', none)).toBe('start');
    expect(keyCommand(' ', 'bar', snapshot('running'), [], 'admin', none)).toBe('pause');
    expect(keyCommand('Enter', 'bar', snapshot('setup'), [], null, none)).toBeNull();
    expect(keyCommand('Enter', 'marshal', snapshot('setup'), [], 'admin', none)).toBeNull();
    expect(keyCommand('Enter', 'driver', snapshot('setup'), [], 'admin', none)).toBe('start');
  });
});
