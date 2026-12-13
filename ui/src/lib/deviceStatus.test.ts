import { describe, expect, it } from 'vitest';
import {
  ACCURACY_WARN_MS,
  deviceLabel,
  deviceLevel,
  deviceStateText,
  deviceStatuses,
  blocksStart,
  missingDevices,
  missingDevicesNotices,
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
  kind: 'legacy_arduino_due',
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
});

describe('deviceStateText', () => {
  it('says each state, and not connected for one it does not know', () => {
    expect(deviceStateText('connected', t)).toBe('Connected');
    expect(deviceStateText('failed', t)).toBe('Failed');
    expect(deviceStateText(retired, t)).toBe('Not connected');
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
      'Relays: Connected (±8 ms)',
    );
  });

  it('falls back to the id for a blank name', () => {
    expect(deviceLabel({ ...due, name: ' ' }, t)).toBe('due: Connected');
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
    expect(missingDevices(all)).toEqual({ blocking: [], missing: [] });
    expect(missingDevices([])).toEqual({ blocking: [], missing: [] });
  });

  it('names the main device and those that pause as blocking, those that warn as missing', () => {
    expect(missingDevices([{ ...due, state: 'failed' }, relays, lights])).toEqual({
      blocking: ['Due', 'lights'],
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
    ).toEqual({ blocking: ['Due'], missing: ['Relays'] });
  });

  it('counts a device whose wiring was refused as blocking, even one that only warns', () => {
    expect(missingDevices([due, { ...relays, state: 'failed', error: 'wiring' }])).toEqual({
      blocking: ['Relays'],
      missing: [],
    });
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
});
