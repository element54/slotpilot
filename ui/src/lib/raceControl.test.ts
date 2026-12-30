import { beforeEach, describe, expect, it, vi } from 'vitest';
import { askMetreLaps, confirmDialog } from './confirm';
import type { DeviceStatus, Snapshot, StartLights } from './protocol';
import { translate } from './i18n';
import {
  blockedBy,
  commandMessage,
  commandQuestion,
  giveCommand,
  notReadyQuestion,
  offeredCommands,
  sensorBounceNotices,
  weatherCall,
} from './raceControl';
import type { ClientMessage } from './protocol';
import { driverRef } from './testDrivers';

vi.mock('./confirm', () => ({ askMetreLaps: vi.fn(), confirmDialog: vi.fn() }));

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const snapshot = (part: Partial<Snapshot>) =>
  ({
    kind: 'race',
    state: 'setup',
    meeting: null,
    start_lights: null,
    chaos_switches: [],
    sensor_bounce: [],
    track: { lanes: [{ name: 'Inside' }] },
    ...part,
  }) as unknown as Snapshot;

const device = (state: string) =>
  ({
    id: 'box',
    name: 'Box',
    main: true,
    on_failure: 'pause',
    state,
    clock: 'main',
    timing_inputs: true,
  }) as unknown as DeviceStatus;

describe('weatherCall', () => {
  const dry = { rain: false, coming: null };
  it('offers rain while dry, dry weather while it rains or rain comes', () => {
    expect(weatherCall({ kind: 'race', state: 'running', weather: dry })).toEqual({ rain: true });
    expect(
      weatherCall({ kind: 'practice', state: 'paused', weather: { rain: true, coming: null } }),
    ).toEqual({ rain: false });
    expect(
      weatherCall({
        kind: 'race',
        state: 'running',
        weather: { rain: false, coming: { rain: true, in_ms: 10_000 } },
      }),
    ).toEqual({ rain: false });
  });

  it('offers nothing without rain, in qualifying or while nothing runs', () => {
    expect(weatherCall({ kind: 'race', state: 'running', weather: undefined })).toBeNull();
    expect(weatherCall({ kind: 'qualifying', state: 'running', weather: dry })).toBeNull();
    expect(weatherCall({ kind: 'race', state: 'setup', weather: dry })).toBeNull();
    expect(weatherCall({ kind: 'race', state: 'between_runs', weather: dry })).toBeNull();
  });
});

describe('offeredCommands', () => {
  it('follows the state of the run', () => {
    expect(offeredCommands(snapshot({}))).toEqual(['start']);
    expect(offeredCommands(snapshot({ state: 'over' }))[0]).toBe('back_to_setup');
  });

  it('knows a race in heats by its meeting', () => {
    const heats = { state: 'running', meeting: {} } as unknown as Partial<Snapshot>;
    expect(offeredCommands(snapshot(heats))).toContain('discard_heat');
  });

  it('has no end of a run in a qualifying of one run, where it would end the whole', () => {
    const lanes = ['Anna', 'Ben'].map((name, i) => ({ driver: driverRef(i + 1, name) }));
    const offered = (lane: number | null, on: object[]) =>
      offeredCommands(
        snapshot({
          kind: 'qualifying',
          state: 'running',
          qualifying: { lane, run: [0] } as unknown as Snapshot['qualifying'],
          track: { lanes: on } as unknown as Snapshot['track'],
        }),
      );
    expect(offered(null, lanes)).toEqual(['pause', 'end', 'restart', 'discard']);
    expect(offered(0, lanes)).toContain('end_run');
    expect(offered(0, [...lanes.slice(0, 1), { driver: null }])).not.toContain('end_run');
    const one = { lane: null, run: [], plan: { runs: [{}] } };
    const group = { kind: 'qualifying', state: 'running', qualifying: one } as object;
    expect(offeredCommands(snapshot(group))).toEqual(['pause', 'end', 'restart', 'discard']);
    // Without any driver every lane drives in its turn.
    expect(offered(0, [{ driver: null }, { driver: null }])).toContain('end_run');
  });

  it('only calls the start off while the lights count down', () => {
    const lights: StartLights = {
      mode: 'f1',
      counting: true,
      step: 2,
      red: 2,
      green: false,
      yellow: false,
      ambers: 0,
      false_starts: [],
    };
    expect(offeredCommands(snapshot({ start_lights: lights }))).toEqual(['pause']);
  });
});

describe('blockedBy', () => {
  it('names the devices a start waits for', () => {
    expect(blockedBy('start', snapshot({}), [device('failed')], t)).toContain('Box');
    expect(blockedBy('start', snapshot({}), [device('connected')], t)).toBeNull();
    expect(blockedBy('start', snapshot({}), [device('updating')], t)).toContain('firmware update');
  });

  it('names the chaos switches that are on', () => {
    const on = snapshot({ state: 'paused', chaos_switches: [0] });
    expect(blockedBy('resume', on, [device('connected')], t)).toContain('Inside');
  });

  it('names the drivers a start would leave out', () => {
    const left = snapshot({
      drivers_without_lane: [{ driver: driverRef(1, 'Anna'), car: null, team: null, drivers: [] }],
    });
    expect(blockedBy('start', left, [device('connected')], t)).toContain('Anna');
  });

  it('never holds back pausing or ending', () => {
    const on = snapshot({ state: 'running', chaos_switches: [0] });
    expect(blockedBy('pause', on, [device('failed')], t)).toBeNull();
    expect(blockedBy('end', on, [device('failed')], t)).toBeNull();
  });
});

describe('sensorBounceNotices', () => {
  it('tells race control of each lane whose sensor bounces, with a tip', () => {
    expect(sensorBounceNotices([], t)).toEqual([]);
    expect(sensorBounceNotices([0, 2], t)).toEqual([
      'Lane 1 sensor bounces: raise the minimum lap time or check the sensor.',
      'Lane 3 sensor bounces: raise the minimum lap time or check the sensor.',
    ]);
  });
});

describe('a start', () => {
  it('carries no name: the service gives the run the name of the next run', async () => {
    expect(commandMessage('start')).toEqual({ type: 'start' });
    const sent: ClientMessage[] = [];
    expect(await giveCommand('start', snapshot({}), (message) => sent.push(message), t)).toBe(true);
    expect(sent).toEqual([{ type: 'start' }]);
  });

  it('asks before starting while the race profile waits for lanes not ready', () => {
    const lanes = [{ name: 'Inside' }, { name: null }, { name: null }];
    const waiting = snapshot({
      track: { lanes } as unknown as Snapshot['track'],
      ready: { lanes: [0, 1, 2], ready: [1], required: true },
    });
    expect(notReadyQuestion(waiting, t)).toBe(
      'Not everyone is ready (Inside, Lane 3 wait) – start anyway?',
    );
    const one = { ...waiting, ready: { lanes: [0, 1], ready: [1], required: true } };
    expect(notReadyQuestion(one, t)).toBe('Not everyone is ready (Inside waits) – start anyway?');
    // Without the rule, or with everyone ready, nothing to ask.
    expect(
      notReadyQuestion({ ...waiting, ready: { ...waiting.ready!, required: false } }, t),
    ).toBeNull();
    expect(notReadyQuestion(snapshot({}), t)).toBeNull();
  });
});

describe('the question before a command', () => {
  beforeEach(() => vi.mocked(confirmDialog).mockReset());

  it('is asked where a command cannot be undone', () => {
    const running = snapshot({ state: 'running' });
    expect(commandQuestion('end', running, t)).toEqual({
      text: 'End the race now with a result?',
      confirm: 'End race',
    });
    expect(commandQuestion('discard', running, t)?.confirm).toBe('Discard race');
    expect(commandQuestion('restart', running, t)).toEqual({
      text: 'Restart the race? The current standings are lost; it begins when you press Start.',
      confirm: 'Restart race',
    });
    expect(commandQuestion('pause', running, t)).toBeNull();
    expect(commandQuestion('end_run', running, t)).toBeNull();
  });

  it('speaks of the heat by its number and of the race as the whole', () => {
    const heats = [1, 2].map(() => ({ round: 'heats', seats: [], driven: false }));
    const meeting = { heats, current_heat: 1 } as unknown as Snapshot['meeting'];
    const second = snapshot({ state: 'running', meeting });
    expect(commandQuestion('discard_heat', second, t)).toEqual({
      text: 'Discard heat 2? It will be driven again.',
      confirm: 'Discard heat 2',
    });
    expect(commandQuestion('end', second, t)).toEqual({
      text: 'End the whole race now with a result?',
      confirm: 'End whole race',
    });
    expect(commandQuestion('discard', second, t)?.text).toBe(
      'Discard the whole race? There will be no result.',
    );
  });

  it('speaks of the group in a qualifying in groups', () => {
    const plan = {
      entrants: [{ driver: driverRef(1, 'Anna Berg'), team: null }],
      runs: [1, 1].map((driver) => ({ seats: [{ lane: 0, driver }], driven: false })),
      current_run: 0,
    };
    const qualifying = { lane: null, plan } as unknown as Snapshot['qualifying'];
    const group = snapshot({ kind: 'qualifying', state: 'running', qualifying });
    expect(offeredCommands(group)).toContain('discard_heat');
    expect(commandQuestion('discard_heat', group, t)).toEqual({
      text: 'Discard group 1? It will be driven again.',
      confirm: 'Discard group 1',
    });
    const alone = { ...group, qualifying: { ...qualifying, lane: 0 } };
    expect(commandQuestion('discard_heat', alone, t)).toEqual({
      text: "Discard Anna's run? It will be driven again.",
      confirm: "Discard Anna's run",
    });
  });

  it('asks about the only final with its article, and about one of several by its number', () => {
    const asked = (rounds: string[], translator = t) => {
      const heats = rounds.map((round) => ({ round, seats: [], driven: false }));
      const meeting = { heats, current_heat: rounds.length - 1 } as unknown as Snapshot['meeting'];
      return commandQuestion('discard_heat', snapshot({ state: 'running', meeting }), translator);
    };
    expect(asked(['heats', 'final'])).toEqual({
      text: 'Discard the final? It will be driven again.',
      confirm: 'Discard final',
    });
    expect(asked(['heats', 'final', 'final'])?.text).toBe(
      'Discard final 2? It will be driven again.',
    );
    const de: typeof t = (key, params) => translate('de', key, params);
    expect(asked(['heats', 'final'], de)?.text).toBe('Finale verwerfen? Danach wird neu gefahren.');
  });

  it('names the metre laps lost when the race ends without them', () => {
    expect(commandQuestion('end', snapshot({ state: 'metre_laps' }), t)).toEqual({
      text: 'End the race without the metre laps?',
      detail:
        'The metre laps are not counted, not even those typed in, and cannot be added afterwards. On the same laps, whoever completed the last lap first wins.',
      confirm: 'End race without metre laps',
    });
  });

  it('says nothing of metre laps in a heat in which nobody owes one', () => {
    const meeting = {
      open_metre_laps: [],
      heats: [{ round: 'heats', seats: [], driven: false }],
      current_heat: 0,
    } as unknown as Snapshot['meeting'];
    const heats = snapshot({ state: 'metre_laps', meeting });
    expect(commandQuestion('end', heats, t)?.text).toBe('End the whole race now with a result?');
    // Discarding the heat asks as ever.
    expect(commandQuestion('discard_heat', heats, t)?.text).toBe(
      'Discard heat 1? It will be driven again.',
    );
  });

  it('takes the metre laps still missing instead of the question', async () => {
    const sent: ClientMessage[] = [];
    const meeting = {
      open_metre_laps: [{ driver: 7, outdated: false }],
    } as unknown as Snapshot['meeting'];
    const give = (command: 'end' | 'discard') =>
      giveCommand(command, snapshot({ state: 'paused', meeting }), (m) => sent.push(m), t);
    vi.mocked(askMetreLaps).mockResolvedValueOnce(null);
    expect(await give('end')).toBe(false);
    expect(sent).toEqual([]);
    vi.mocked(askMetreLaps).mockResolvedValueOnce([{ driver: 7, marks: 47 }]);
    expect(await give('end')).toBe(true);
    expect(sent).toEqual([{ type: 'end', metre_laps: [{ driver: 7, marks: 47 }] }]);
    expect(confirmDialog).not.toHaveBeenCalled();
    // Any other command asks as ever.
    vi.mocked(confirmDialog).mockResolvedValueOnce(true);
    expect(await give('discard')).toBe(true);
    expect(sent[1]).toEqual({ type: 'discard' });
  });

  it('takes the metre laps missing in a race of one run, until its time is up', async () => {
    const sent: ClientMessage[] = [];
    const open_metre_lap_lanes = [0, 1];
    const end = (state: 'running' | 'paused' | 'metre_laps') =>
      giveCommand('end', { ...snapshot({ state }), open_metre_lap_lanes }, (m) => sent.push(m), t);
    for (const state of ['running', 'paused'] as const) {
      vi.mocked(askMetreLaps).mockResolvedValueOnce([{ lane: 1, marks: 47 }]);
      expect(await end(state)).toBe(true);
      expect(sent.pop()).toEqual({ type: 'end', metre_laps: [{ lane: 1, marks: 47 }] });
    }
    expect(confirmDialog).not.toHaveBeenCalled();
    // Then their fields are open already.
    vi.mocked(confirmDialog).mockResolvedValueOnce(true);
    expect(await end('metre_laps')).toBe(true);
    expect(sent).toEqual([{ type: 'end' }]);
  });

  it('holds the end back until it is confirmed', async () => {
    const sent: ClientMessage[] = [];
    const end = () =>
      giveCommand('end', snapshot({ state: 'metre_laps' }), (message) => sent.push(message), t);
    vi.mocked(confirmDialog).mockResolvedValueOnce(false);
    expect(await end()).toBe(false);
    expect(sent).toEqual([]);
    vi.mocked(confirmDialog).mockResolvedValueOnce(true);
    expect(await end()).toBe(true);
    expect(sent).toEqual([{ type: 'end' }]);
    expect(confirmDialog).toHaveBeenLastCalledWith(
      t,
      'End the race without the metre laps?',
      expect.objectContaining({ danger: true, confirm: 'End race without metre laps' }),
    );
  });
});
