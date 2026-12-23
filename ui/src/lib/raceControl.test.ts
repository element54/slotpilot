import { describe, expect, it } from 'vitest';
import type { DeviceStatus, Snapshot, StartLights } from './protocol';
import { translate } from './i18n';
import {
  blockedBy,
  commandMessage,
  giveCommand,
  notReadyQuestion,
  offeredCommands,
  sensorBounceNotices,
  weatherCall,
} from './raceControl';
import type { ClientMessage } from './protocol';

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
