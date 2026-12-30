import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { LayoutDetail } from '../api';
import { starterLayout } from '../blockLayouts/format';
import type { Snapshot } from '../protocol';
import {
  asksMetreLaps,
  changesDrivers,
  drawAgain,
  foldedCommands,
  keyCommand,
  notesPositions,
  showsRaceCommands,
} from './raceCommands';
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
  it('shows them to race control alone, whatever the race does', () => {
    for (const state of ['setup', 'running', 'paused', 'between_runs', 'over']) {
      expect(showsRaceCommands('slotpilot-tv', snapshot(state), 'race_control')).toBe(true);
      expect(showsRaceCommands('slotpilot-tv', snapshot(state), 'admin')).toBe(true);
      expect(showsRaceCommands('slotpilot-tv', snapshot(state), null)).toBe(false);
    }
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

  it('leaves the phone its own button to call a countdown off', () => {
    expect(showsRaceCommands('slotpilot-phone', snapshot('setup'), 'admin')).toBe(true);
    expect(showsRaceCommands('slotpilot-phone', snapshot('setup', 1), 'admin')).toBe(false);
    expect(showsRaceCommands('slotpilot-phone', snapshot('paused'), 'admin')).toBe(true);
    expect(showsRaceCommands('slotpilot-phone', snapshot('running'), null)).toBe(false);
    expect(showsRaceCommands('slotpilot-phone', snapshot('over'), 'admin')).toBe(true);
  });
});

describe('foldedCommands', () => {
  const folded = (view: string, state: string, red = 0) =>
    foldedCommands(view, snapshot(state, red), 'admin');

  it('leaves the pause alone over a view during a run, else all', () => {
    for (const view of ['slotpilot-tv', 'slotpilot-vintage', 'slotpilot-bracket']) {
      expect(folded(view, 'running')).toEqual({ elsewhere: [] });
      for (const state of ['setup', 'paused', 'between_runs', 'metre_laps', 'over']) {
        expect(folded(view, state), state).toBeNull();
      }
    }
  });

  it('folds none in a countdown, which the pause calls off', () => {
    expect(folded('slotpilot-tv', 'setup', 2)).toBeNull();
  });

  it("folds all beside the phone's own pause or resume, and none without one", () => {
    const elsewhere = ['pause', 'resume'];
    expect(folded('slotpilot-phone', 'running')).toEqual({ elsewhere });
    expect(folded('slotpilot-phone', 'paused')).toEqual({ elsewhere });
    expect(folded('slotpilot-phone', 'between_runs')).toBeNull();
  });
});

describe('changesDrivers', () => {
  const practice = (state: string, elapsed_ms = 0, limit: number | null = null) =>
    ({
      ...snapshot(state),
      kind: 'practice',
      practice: { time_limit_ms: limit },
      elapsed_ms,
    }) as unknown as Snapshot;
  const changes = (now: Snapshot, view = 'slotpilot-tv', role: 'admin' | null = 'admin') =>
    changesDrivers(view, now, role);

  it('is offered in setup before any run, but not once the lights count down', () => {
    expect(changes(snapshot('setup'))).toBe(true);
    expect(changes(practice('setup'))).toBe(true);
    expect(changes(snapshot('setup', 2))).toBe(false);
  });

  it('is offered in a practice, chaos included, until its time is up', () => {
    expect(changes(practice('running'))).toBe(true);
    expect(changes(practice('paused'))).toBe(true);
    expect(changes(practice('running', 59_999, 60_000))).toBe(true);
    expect(changes(practice('running', 60_000, 60_000))).toBe(false);
    expect(changes(practice('over'))).toBe(false);
  });

  it('is not offered during or between other runs, nor without a login', () => {
    for (const state of ['running', 'paused', 'between_runs', 'metre_laps', 'over']) {
      expect(changes(snapshot(state)), state).toBe(false);
    }
    expect(changes(snapshot('setup'), 'slotpilot-tv', null)).toBe(false);
    expect(changes(practice('running'), 'slotpilot-tv', null)).toBe(false);
  });

  it('is offered on every design, but never in place of the chaos button', () => {
    for (const { id } of viewEntries()) {
      expect(changes(snapshot('setup'), id), id).toBe(true);
      expect(changes(practice('running'), id), id).toBe(id !== 'slotpilot-chaos');
    }
  });
});

describe('asksMetreLaps', () => {
  const lanes = [{ driver: { id: 1, name: 'Anna' } }, { driver: null }];
  const timeUp = (metre_lap?: string) =>
    ({
      ...snapshot('metre_laps'),
      track: { lanes },
      meeting: metre_lap
        ? { current_heat: 0, heats: [{ seats: [{ lane: 0, driver: 1, metre_lap }] }] }
        : null,
    }) as unknown as Snapshot;

  it('asks race control alone, once somebody owes one', () => {
    expect(asksMetreLaps('slotpilot-tv', timeUp(), 'race_control')).toBe(true);
    expect(asksMetreLaps('slotpilot-tv', timeUp('owed'), 'admin')).toBe(true);
    expect(asksMetreLaps('slotpilot-tv', timeUp('position'), 'admin')).toBe(false);
    expect(asksMetreLaps('slotpilot-tv', timeUp(), null)).toBe(false);
    const over = { ...timeUp(), state: 'over' } as Snapshot;
    expect(asksMetreLaps('slotpilot-tv', over, 'admin')).toBe(false);
  });

  it('asks on every view but the chaos button', () => {
    const ids = viewEntries().map((entry) => entry.id);
    expect(ids.filter((id) => !asksMetreLaps(id, timeUp(), 'admin'))).toEqual(['slotpilot-chaos']);
  });
});

describe('notesPositions', () => {
  const lanes = [{ driver: { id: 1, name: 'Anna' } }, { driver: null }];
  const driver = { id: 1, name: 'Anna', short_name: 'Anna' };
  const between = (metre_lap: string, more: object = {}) =>
    ({
      ...snapshot('between_runs'),
      track: { lanes },
      meeting: {
        entrants: [{ driver }],
        heats: [{ driven: true, seats: [{ lane: 0, driver: 1, metre_lap }] }],
      },
      ...more,
    }) as unknown as Snapshot;

  it('offers it between the heats, while a car goes on from where it stands', () => {
    expect(notesPositions('slotpilot-tv', between('position'), 'race_control')).toBe(true);
    expect(notesPositions('slotpilot-phone', between('position'), 'admin')).toBe(true);
    expect(notesPositions('slotpilot-tv', between('owed'), 'admin')).toBe(false);
    const running = between('position', { state: 'running' });
    expect(notesPositions('slotpilot-tv', running, 'admin')).toBe(false);
    const { start_lights } = snapshot('setup', 2);
    const countdown = between('position', { start_lights });
    expect(notesPositions('slotpilot-tv', countdown, 'admin')).toBe(false);
  });

  it('is neither for a display without a login nor for the chaos button', () => {
    expect(notesPositions('slotpilot-tv', between('position'), null)).toBe(false);
    expect(notesPositions('slotpilot-chaos', between('position'), 'admin')).toBe(false);
  });
});

describe('drawAgain', () => {
  const heats = [{ driven: false, seats: [{ lane: 0, driver: 1 }] }];
  const qualifying = (more: object = {}) =>
    ({
      ...snapshot('setup'),
      kind: 'qualifying',
      qualifying: { lane: null, plan: { entrants: [], runs: heats } },
      ...more,
    }) as unknown as Snapshot;
  const race = (order: string, more: object = {}) =>
    ({
      ...snapshot('setup'),
      meeting: { order, entrants: [], heats },
      ...more,
    }) as unknown as Snapshot;
  const draws = (shown: Snapshot) => drawAgain('slotpilot-tv', shown, 'race_control');

  it('draws the groups or the order of a qualifying before its start', () => {
    expect(draws(qualifying())).toEqual({ type: 'draw_qualifying_order' });
    const alone = { lane: 2, plan: { entrants: [], runs: heats } };
    expect(draws(qualifying({ qualifying: alone }))).toEqual({ type: 'draw_qualifying_order' });
    for (const state of ['running', 'paused', 'between_runs', 'over']) {
      expect(draws(qualifying({ state })), state).toBeNull();
    }
    expect(draws(qualifying({ start_lights: snapshot('setup', 2).start_lights }))).toBeNull();
  });

  it('draws none where nothing is drawn', () => {
    expect(draws(qualifying({ qualifying: { lane: null, plan: null } }))).toBeNull();
    const nobody = { lane: null, plan: { entrants: [], runs: [] } };
    expect(draws(qualifying({ qualifying: nobody }))).toBeNull();
    expect(draws(snapshot('setup'))).toBeNull();
  });

  it('draws the start order of a race in heats only where it is drawn', () => {
    expect(draws(race('random'))).toEqual({ type: 'draw_start_order' });
    expect(draws(race('manual'))).toBeNull();
    expect(draws(race('qualifying'))).toBeNull();
    expect(draws(race('random', { state: 'between_runs' }))).toBeNull();
    // Left over from the race chosen before.
    expect(draws(race('random', { kind: 'practice' }))).toBeNull();
  });

  it('is neither for a display without a login nor for the chaos button', () => {
    expect(drawAgain('slotpilot-tv', qualifying(), null)).toBeNull();
    expect(drawAgain('slotpilot-chaos', qualifying(), 'admin')).toBeNull();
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
    expect(foldedCommands('bar', snapshot('running'), 'admin')).toBeNull();
  });

  it('shows them as the chaos button and the phone do', () => {
    expect(showsRaceCommands('marshal', snapshot('setup'), 'admin')).toBe(true);
    expect(showsRaceCommands('marshal', snapshot('running'), 'admin')).toBe(false);
    expect(showsRaceCommands('marshal', snapshot('setup', 2), 'admin')).toBe(false);
    expect(showsRaceCommands('driver', snapshot('setup'), 'admin')).toBe(true);
    expect(showsRaceCommands('driver', snapshot('paused'), 'admin')).toBe(true);
    expect(foldedCommands('driver', snapshot('paused'), 'admin')).not.toBeNull();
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
