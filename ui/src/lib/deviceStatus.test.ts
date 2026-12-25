import { describe, expect, it } from 'vitest';
import {
  ACCURACY_WARN_MS,
  deviceLabel,
  deviceLevel,
  deviceStateText,
  deviceStatuses,
  blocksStart,
  clockIssue,
  clockNotices,
  clockText,
  configNotice,
  missingDevices,
  missingDevicesNotices,
  powerBypassNotices,
  updatingNotice,
} from './deviceStatus';
import { translate } from './i18n';
import type { DeviceStatus } from './protocol';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

/** A state this UI does not know, such as one the service dropped. */
const retired = 'retired' as string as DeviceStatus['state'];

const due: DeviceStatus = {
  id: 'due',
  name: 'Due',
  kind: 'cockpitxp_arduino_due',
  main: true,
  on_failure: 'pause',
  port: '/dev/ttyACM0',
  box_number: null,
  address: null,
  uid: null,
  state: 'connected',
  error: null,
  detail: null,
  clock: 'main',
  timing_inputs: true,
  accuracy_ms: null,
  interruption: null,
  found_config: null,
  start_lights: [],
  control_unit: null,
};

const relays: DeviceStatus = {
  ...due,
  id: 'relays',
  name: 'Relays',
  kind: 'osrp_tcp',
  main: false,
  on_failure: 'warn',
  clock: 'synced',
  port: null,
  state: 'connecting',
};

describe('deviceLevel', () => {
  it('colours each state', () => {
    expect(deviceLevel(due)).toBe('ok');
    expect(deviceLevel({ ...due, state: 'connecting' })).toBe('warn');
    expect(deviceLevel({ ...due, state: 'testing' })).toBe('warn');
    expect(deviceLevel({ ...due, state: 'failed' })).toBe('error');
    expect(deviceLevel({ ...due, state: retired })).toBe('off');
  });

  it('warns of a device timed too loosely', () => {
    expect(deviceLevel({ ...relays, state: 'connected', accuracy_ms: ACCURACY_WARN_MS })).toBe(
      'ok',
    );
    expect(deviceLevel({ ...relays, state: 'connected', accuracy_ms: ACCURACY_WARN_MS + 3 })).toBe(
      'warn',
    );
  });

  it('warns of a clock still being matched or not matched', () => {
    expect(deviceLevel({ ...relays, state: 'connected', clock: 'syncing' })).toBe('warn');
    expect(deviceLevel({ ...relays, state: 'connected', clock: 'unsynced' })).toBe('warn');
  });

  it('never warns of the clock of a device without timing inputs', () => {
    const lights = { ...relays, state: 'connected' as const, timing_inputs: false };
    expect(deviceLevel({ ...lights, clock: 'unsynced' })).toBe('ok');
    expect(deviceLevel({ ...lights, clock: 'syncing' })).toBe('ok');
    expect(deviceLevel({ ...lights, accuracy_ms: 40 })).toBe('ok');
  });
});

describe('deviceStateText', () => {
  it('says each state, and not connected for one it does not know', () => {
    expect(deviceStateText(due, t)).toBe('Connected');
    expect(deviceStateText({ ...due, state: 'failed' }, t)).toBe('Failed');
    expect(deviceStateText({ ...due, state: retired }, t)).toBe('Not connected');
  });
});

describe('deviceLabel', () => {
  it('names the device and its state', () => {
    expect(deviceLabel(due, t)).toBe('Due: Connected');
    expect(deviceLabel(relays, t)).toBe('Relays: Connecting …');
    expect(deviceLabel({ ...relays, state: retired }, t)).toBe('Relays: Not connected');
  });

  it('adds how closely its times are put on the main clock', () => {
    expect(deviceLabel({ ...relays, state: 'connected', accuracy_ms: 8 }, t)).toBe(
      'Relays: Connected (Clock matched · ±8 ms)',
    );
    expect(deviceLabel({ ...relays, state: 'connected', clock: 'syncing' }, t)).toBe(
      'Relays: Connected (Matching clock …)',
    );
  });

  it('falls back to the id for a blank name', () => {
    expect(deviceLabel({ ...due, name: ' ' }, t)).toBe('due: Connected');
  });
});

describe('an interrupted device', () => {
  const broken: DeviceStatus = {
    ...relays,
    state: 'connected',
    accuracy_ms: 2,
    interruption: { passes_follow: true },
  };

  it('is warned of, not shown as failed or not connected', () => {
    expect(deviceLevel(broken)).toBe('warn');
    expect(deviceLabel(broken, t)).toBe('Relays: Connection interrupted, reconnecting …');
  });

  it('keeps nothing from starting and is not missing', () => {
    expect(missingDevices([{ ...due, interruption: { passes_follow: true } }, broken])).toEqual({
      blocking: [],
      syncing: [],
      missing: [],
    });
  });

  it('is only interrupted while it counts as connected', () => {
    expect(deviceLevel({ ...broken, state: 'failed' })).toBe('error');
    expect(deviceStateText({ ...broken, state: 'updating' }, t)).toBe('Firmware update');
  });
});

describe('deviceStatuses', () => {
  it('gives each device its dot by id', () => {
    expect(deviceStatuses([due, relays], t)).toEqual({
      due: { level: 'ok', label: 'Due: Connected' },
      relays: { level: 'warn', label: 'Relays: Connecting …' },
    });
  });
});

describe('missingDevices', () => {
  const lights: DeviceStatus = { ...relays, id: 'lights', name: ' ', on_failure: 'pause' };

  it('is empty while every device is connected', () => {
    const all = [
      due,
      { ...relays, state: 'connected' as const },
      { ...lights, state: 'connected' as const },
    ];
    expect(missingDevices(all)).toEqual({ blocking: [], syncing: [], missing: [] });
    expect(missingDevices([])).toEqual({ blocking: [], syncing: [], missing: [] });
  });

  it('names the main device and those that pause as blocking, those that warn as missing', () => {
    expect(missingDevices([{ ...due, state: 'failed' }, relays, lights])).toEqual({
      blocking: ['Due', 'lights'],
      syncing: [],
      missing: ['Relays'],
    });
  });

  it('counts the main device as blocking whatever it says on failure', () => {
    expect(
      missingDevices([{ ...due, on_failure: 'warn', state: 'connecting' }, relays]).blocking,
    ).toEqual(['Due']);
  });

  it('counts a device under test or in a state it does not know as not connected', () => {
    expect(
      missingDevices([
        { ...due, state: 'testing' },
        { ...relays, state: retired },
      ]),
    ).toEqual({ blocking: ['Due'], syncing: [], missing: ['Relays'] });
  });

  it('counts a device whose wiring was refused as blocking, even one that only warns', () => {
    expect(missingDevices([due, { ...relays, state: 'failed', error: 'wiring' }])).toEqual({
      blocking: ['Relays'],
      syncing: [],
      missing: [],
    });
  });
});

describe('a device whose firmware is updated', () => {
  const updated: DeviceStatus = { ...due, state: 'updating' };

  it('is yellow and says so', () => {
    expect(deviceLevel(updated)).toBe('warn');
    expect(deviceStateText({ ...due, state: 'updating' }, t)).toBe('Firmware update');
  });

  it('holds the start, but is not called missing', () => {
    expect(missingDevices([updated, { ...relays, state: 'connected' }]).blocking).toEqual(['Due']);
    expect(missingDevicesNotices([updated, { ...relays, state: 'connected' }], t)).toEqual({
      blocking: null,
      missing: null,
    });
    expect(updatingNotice([relays, updated], t)).toContain('firmware update');
    expect(updatingNotice([relays, due], t)).toBeNull();
    // Another one that is really gone still is.
    const lost: DeviceStatus = { ...relays, on_failure: 'pause', state: 'failed', error: 'lost' };
    expect(missingDevicesNotices([updated, lost], t).blocking).toContain('Relays');
  });
});

describe('blocksStart', () => {
  it('holds the start for the main device, pausing devices and refused wiring', () => {
    expect(blocksStart({ ...due, on_failure: 'warn' })).toBe(true);
    expect(blocksStart({ ...relays, on_failure: 'pause' })).toBe(true);
    expect(blocksStart({ ...relays, error: 'wiring' })).toBe(true);
    expect(blocksStart(relays)).toBe(false);
  });
});

describe('missingDevices with clocks', () => {
  const matching: DeviceStatus = { ...relays, state: 'connected', clock: 'syncing' };

  it('holds the start for a connected device with timing inputs matching its clock', () => {
    expect(missingDevices([due, matching])).toEqual({
      blocking: [],
      syncing: ['Relays'],
      missing: [],
    });
  });

  it('never holds it for an unmatched clock or a device without timing inputs', () => {
    expect(
      missingDevices([
        due,
        { ...matching, clock: 'unsynced' },
        { ...matching, id: 'lights', timing_inputs: false },
      ]),
    ).toEqual({ blocking: [], syncing: [], missing: [] });
  });

  it('lets a running race go on while a clock is matched', () => {
    expect(missingDevices([due, matching], true).syncing).toEqual([]);
  });
});

describe('missingDevicesNotices', () => {
  it('says nothing while every device is connected', () => {
    expect(missingDevicesNotices([due], t)).toEqual({ blocking: null, missing: null });
  });

  it('says which devices keep a run from starting and which it goes on without', () => {
    const lights: DeviceStatus = { ...relays, id: 'lights', name: 'Lights', on_failure: 'pause' };
    const spare: DeviceStatus = { ...relays, id: 'spare', name: 'Spare', state: 'failed' };
    expect(missingDevicesNotices([due, lights, relays, spare], t)).toEqual({
      blocking: 'A run cannot start until these devices are connected: Lights.',
      missing: 'Not connected, the run goes on without them: Relays, Spare.',
    });
  });

  it('names a device matching its clock among those the start waits for', () => {
    const lights: DeviceStatus = { ...relays, id: 'lights', name: 'Lights', on_failure: 'pause' };
    const matching: DeviceStatus = { ...relays, state: 'connected', clock: 'syncing' };
    expect(missingDevicesNotices([due, lights, matching], t).blocking).toBe(
      'A run cannot start until these devices are ready: Lights, Relays (matching its clock …).',
    );
    expect(missingDevicesNotices([due, matching], t, true).blocking).toBeNull();
  });
});

describe('clockIssue', () => {
  const connected: DeviceStatus = { ...relays, state: 'connected', accuracy_ms: 2 };

  it('has none for the main device or a closely matched clock', () => {
    expect(clockIssue(due)).toBeNull();
    expect(clockIssue(connected)).toBeNull();
    expect(clockIssue({ ...connected, accuracy_ms: ACCURACY_WARN_MS })).toBeNull();
  });

  it('names a loose, a matching and an unmatched clock', () => {
    expect(clockIssue({ ...connected, accuracy_ms: ACCURACY_WARN_MS + 1 })).toBe('loose');
    expect(clockIssue({ ...connected, clock: 'syncing', accuracy_ms: null })).toBe('syncing');
    expect(clockIssue({ ...connected, clock: 'unsynced', accuracy_ms: null })).toBe('unsynced');
  });

  it('has none for a device without timing inputs or not connected', () => {
    expect(clockIssue({ ...connected, clock: 'unsynced', timing_inputs: false })).toBeNull();
    expect(clockIssue({ ...relays, clock: 'syncing' })).toBeNull();
  });
});

describe('clockText', () => {
  it('says how the clock is matched and how closely', () => {
    expect(clockText({ ...relays, state: 'connected', accuracy_ms: 2 }, t)).toBe(
      'Clock matched · ±2 ms',
    );
    expect(clockText({ ...relays, state: 'connected', clock: 'unsynced' }, t)).toBe(
      'Clock not matched',
    );
  });

  it('says nothing for the main device, one without timing inputs or not connected', () => {
    expect(clockText(due, t)).toBeNull();
    expect(clockText({ ...relays, state: 'connected', timing_inputs: false }, t)).toBeNull();
    expect(clockText(relays, t)).toBeNull();
  });
});

describe('clockNotices', () => {
  const loose: DeviceStatus = { ...relays, state: 'connected', accuracy_ms: 9 };
  const matching: DeviceStatus = {
    ...relays,
    id: 'lap',
    name: 'Lap box',
    state: 'connected',
    clock: 'syncing',
  };
  const unmatched: DeviceStatus = { ...matching, id: 'pit', name: 'Pit', clock: 'unsynced' };

  it('warns of each device whose times are not closely on the main clock', () => {
    expect(clockNotices([due, loose, unmatched], false, t)).toEqual([
      'Relays: times only to ±9 ms',
      'Pit: clock not matched, times as they arrive',
    ]);
  });

  it('warns of a clock being matched only during a run, else the start waits for it', () => {
    expect(clockNotices([matching], false, t)).toEqual([]);
    expect(clockNotices([matching], true, t)).toEqual(['Lap box: matching its clock …']);
  });
});

describe('configNotice', () => {
  const t = (key: string, params?: Record<string, unknown>) => `${key} ${JSON.stringify(params)}`;

  it('says when a device held a configuration not of this track profile', () => {
    const base = { id: 'relays', name: 'Relays', found_config: null };
    expect(configNotice(base, t)).toBeNull();
    expect(configNotice({ ...base, found_config: 'foreign' }, t)).toBe(
      'race.devices.foreign_config {"device":"Relays"}',
    );
    expect(configNotice({ ...base, name: ' ', found_config: 'other_wiring' }, t)).toBe(
      'race.devices.other_wiring {"device":"relays"}',
    );
  });
});

describe('powerBypassNotices', () => {
  it('names each device whose track power SlotPilot cannot switch off', () => {
    const box: DeviceStatus = { ...due, id: 'box', name: 'Box', kind: 'bepfe' };
    expect(powerBypassNotices([due, box, { ...box, power_bypassed: false }], t)).toEqual([]);
    const bridged = { ...box, power_bypassed: true };
    expect(powerBypassNotices([due, bridged], t)).toEqual([
      'Box: its bridge switch is on, so SlotPilot cannot switch the track power off.',
    ]);
    expect(
      powerBypassNotices([{ ...bridged, name: ' ' }], (key, params) =>
        translate('de', key, params),
      ),
    ).toEqual([
      'box: Die Überbrückung ist eingeschaltet, SlotPilot kann den Fahrstrom nicht abschalten.',
    ]);
  });
});
