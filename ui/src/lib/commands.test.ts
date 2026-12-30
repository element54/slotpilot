import { describe, expect, it } from 'vitest';
import {
  chaosSwitchNotice,
  commandBlockedBy,
  stateBadge,
  commandsFor,
  needsController,
} from './commands';
import { translate } from './i18n';

describe('commandsFor', () => {
  it('has the start first wherever there is one, as what shows after it stands beside it', () => {
    for (const state of ['setup', 'between_runs'] as const) {
      expect(commandsFor(state, 'heats')[0], state).toBe('start');
    }
  });

  it('offers the race commands that fit the state', () => {
    expect(commandsFor('setup')).toEqual(['start']);
    expect(commandsFor('running')).toEqual(['pause', 'end', 'restart', 'discard']);
    expect(commandsFor('paused')).toEqual(['resume', 'end', 'restart', 'discard']);
    expect(commandsFor('over')).toEqual(['back_to_setup', 'restart', 'discard']);
  });

  it('ends the run of a driver who qualifies alone on the lane of all', () => {
    expect(commandsFor('running', 'lanes')).toEqual([
      'pause',
      'end_run',
      'end',
      'restart',
      'discard',
    ]);
    expect(commandsFor('between_runs', 'lanes')).toEqual(['start', 'end', 'restart', 'discard']);
  });

  it('ends or discards a heat and starts the next in a race in heats', () => {
    expect(commandsFor('setup', 'heats')).toEqual(['start']);
    expect(commandsFor('running', 'heats')).toEqual([
      'pause',
      'end_run',
      'discard_heat',
      'end',
      'restart',
      'discard',
    ]);
    expect(commandsFor('paused', 'heats')).toEqual([
      'resume',
      'end_run',
      'discard_heat',
      'end',
      'restart',
      'discard',
    ]);
    expect(commandsFor('between_runs', 'heats')).toEqual(['start', 'end', 'restart', 'discard']);
    expect(commandsFor('over', 'heats')).toEqual(['back_to_setup', 'restart', 'discard']);
  });

  it('leaves the metre laps to their entry, but for ending without them', () => {
    expect(commandsFor('metre_laps')).toEqual(['end', 'restart', 'discard']);
    expect(commandsFor('metre_laps', 'heats')).toEqual([
      'discard_heat',
      'end',
      'restart',
      'discard',
    ]);
  });

  it('discards a group or driver of a qualifying whose drivers take turns', () => {
    for (const turns of ['groups', 'drivers'] as const) {
      expect(commandsFor('running', turns)).toEqual([
        'pause',
        'end_run',
        'discard_heat',
        'end',
        'restart',
        'discard',
      ]);
      expect(commandsFor('between_runs', turns)).toEqual(['start', 'end', 'restart', 'discard']);
    }
  });
});

describe('while the start lights count down', () => {
  it('offer calling the start off instead of starting or resuming', () => {
    expect(commandsFor('setup', null, true)).toEqual(['pause']);
    expect(commandsFor('paused', null, true)).toEqual(['pause', 'end', 'restart', 'discard']);
    expect(commandsFor('between_runs', null, true)).toEqual(['pause', 'end', 'restart', 'discard']);
  });
});

describe('needsController', () => {
  it('holds back starting and resuming without a connected controller', () => {
    expect(needsController('start')).toBe(true);
    expect(needsController('resume')).toBe(true);
  });

  it('lets race control pause, end and discard at any time', () => {
    for (const command of [
      'pause',
      'end',
      'end_run',
      'restart',
      'discard',
      'back_to_setup',
    ] as const) {
      expect(needsController(command)).toBe(false);
    }
  });
});

describe('commandBlockedBy', () => {
  const devices = 'A run cannot start until these devices are connected: Relays.';
  const switches = 'Chaos switch on: Ben.';

  it('gives the notice that holds starting and resuming back, the devices first', () => {
    expect(commandBlockedBy('start', [devices, switches])).toBe(devices);
    expect(commandBlockedBy('resume', [null, switches])).toBe(switches);
  });

  it('holds back nothing without a notice, nor commands that always work', () => {
    expect(commandBlockedBy('start', [null, null])).toBeNull();
    expect(commandBlockedBy('pause', [devices, switches])).toBeNull();
  });
});

describe('stateBadge', () => {
  it('says the state of the run', () => {
    expect(stateBadge('setup', false)).toEqual({ key: 'status.setup', look: null });
    expect(stateBadge('running', true)).toEqual({ key: 'status.running', look: 'running' });
    expect(stateBadge('paused', true)).toEqual({ key: 'status.paused', look: 'paused' });
  });

  it('says not connected instead of ready while devices keep the start back', () => {
    expect(stateBadge('setup', true)).toEqual({ key: 'devices.state.off', look: 'paused' });
    expect(stateBadge('between_runs', true)).toEqual({ key: 'devices.state.off', look: 'paused' });
    expect(stateBadge('setup', true, true)).toEqual({
      key: 'devices.state.updating',
      look: 'paused',
    });
    expect(stateBadge('over', true)).toEqual({ key: 'status.over', look: null });
  });
});

describe('chaosSwitchNotice', () => {
  const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate('en', key, params);
  const lane = (index: number) => ['Anna', 'Ben'][index];

  it('names the switches that are on, and nothing while none is', () => {
    expect(chaosSwitchNotice([], lane, t)).toBeNull();
    expect(chaosSwitchNotice([1, null], lane, t)).toBe(
      'Chaos switch on: Ben, without a lane. The race goes on once it is off.',
    );
  });

  it('names a lane once, with a switch of its own and one it shares', () => {
    expect(chaosSwitchNotice([0, 0, 1], lane, t)).toBe(
      'Chaos switch on: Anna, Ben. The race goes on once it is off.',
    );
  });
});
