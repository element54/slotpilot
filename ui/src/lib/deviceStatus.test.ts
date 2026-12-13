import { describe, expect, it } from 'vitest';
import { ACCURACY_WARN_MS, deviceLabel, deviceLevel, deviceStatuses } from './deviceStatus';
import { translate } from './i18n';
import type { DeviceStatus } from './protocol';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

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
  accuracy_ms: null,
};

const relays: DeviceStatus = {
  ...due,
  id: 'relays',
  name: 'Relays',
  kind: 'osrp_tcp',
  main: false,
  on_failure: 'warn',
  port: null,
  state: 'inactive',
};

describe('deviceLevel', () => {
  it('colours each state', () => {
    expect(deviceLevel(due)).toBe('ok');
    expect(deviceLevel({ ...due, state: 'connecting' })).toBe('warn');
    expect(deviceLevel({ ...due, state: 'testing' })).toBe('warn');
    expect(deviceLevel({ ...due, state: 'failed' })).toBe('error');
    expect(deviceLevel(relays)).toBe('off');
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

describe('deviceLabel', () => {
  it('names the device and its state', () => {
    expect(deviceLabel(due, t)).toBe('Due: Connected');
    expect(deviceLabel(relays, t)).toBe('Relays: Not connected (in a later version)');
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
      relays: { level: 'off', label: 'Relays: Not connected (in a later version)' },
    });
  });
});
