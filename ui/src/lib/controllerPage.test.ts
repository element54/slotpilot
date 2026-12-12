import { describe, expect, it } from 'vitest';
import type { ControllerSetting, FoundDevice } from './api';
import {
  changesOf,
  chosen,
  formValue,
  groupSettings,
  isKey,
  foundDeviceName,
  lockedBecause,
  sortFoundDevices,
  refreshForm,
  showsFirmware,
  showsKeys,
  versionFromFileName,
  stillCleared,
  toggled,
  valueProblem,
  deviceNameProblem,
  keyState,
} from './controllerPage';

function setting(fields: Partial<ControllerSetting>): ControllerSetting {
  return {
    key: 'key',
    type: 'bool',
    type_name: 'bool',
    min: null,
    max: null,
    step: null,
    unit: null,
    values: [],
    value: '0',
    empty: null,
    auth: false,
    restart: false,
    pending: false,
    group: null,
    label: 'Label',
    help: null,
    ...fields,
  };
}

const radios = setting({
  key: 'radios',
  type: 'set',
  type_name: 'set',
  values: ['wifi', 'ble'],
  value: 'wifi,ble',
  auth: true,
  group: 'Radio',
});
const password = setting({
  key: 'wifi_password',
  type: 'secret',
  type_name: 'secret',
  max: 8,
  value: null,
  empty: true,
  group: 'Radio',
});
const brightness = setting({
  key: 'brightness',
  type: 'int',
  type_name: 'int',
  min: 0,
  max: 100,
  step: 10,
  value: '60',
});
const mode = setting({
  key: 'mode',
  type: 'enum',
  type_name: 'enum',
  values: ['a', 'b'],
  value: 'a',
  group: 'Lamp',
});

describe('groupSettings', () => {
  it('keeps each group together, in the order the groups first come', () => {
    const groups = groupSettings([radios, brightness, mode, password]);
    expect(groups.map((group) => [group.group, group.settings.map((s) => s.key)])).toEqual([
      ['Radio', ['radios', 'wifi_password']],
      [null, ['brightness']],
      ['Lamp', ['mode']],
    ]);
  });
});

describe('lockedBecause', () => {
  const free = {
    mayChange: true,
    transport: 'serial',
    keyStored: false,
  };

  it('lets protected settings change only with a kept key', () => {
    expect(lockedBecause(radios, free)).toBe('no_key');
    expect(lockedBecause(radios, { ...free, keyStored: true })).toBeNull();
  });

  it('locks types it does not know', () => {
    expect(lockedBecause(setting({ type: 'unknown', type_name: 'rgb' }), free)).toBe('unknown');
  });

  it('sends secrets only over a serial link or Bluetooth LE', () => {
    expect(lockedBecause(password, free)).toBeNull();
    expect(lockedBecause(password, { ...free, transport: 'ble' })).toBeNull();
    expect(lockedBecause(password, { ...free, transport: 'tcp' })).toBe('insecure');
  });

  it('changes nothing during a run', () => {
    expect(lockedBecause(brightness, free)).toBeNull();
    expect(lockedBecause(brightness, { ...free, mayChange: false })).toBe('run');
  });
});

describe('values', () => {
  it('starts secrets empty and the others at their value', () => {
    expect(formValue(password)).toBe('');
    expect(formValue(brightness)).toBe('60');
  });

  it('toggles choices of a set in the order of its values', () => {
    expect(toggled(radios, 'ble', 'wifi', true)).toBe('wifi,ble');
    expect(toggled(radios, 'wifi,ble', 'wifi', false)).toBe('ble');
    expect(chosen('')).toEqual([]);
  });

  it('finds values a setting does not take', () => {
    expect(valueProblem(brightness, '80')).toBeNull();
    expect(valueProblem(brightness, '85')).toBe('step');
    expect(valueProblem(brightness, '110')).toBe('range');
    expect(valueProblem(brightness, '1e2')).toBe('number');
    expect(valueProblem(password, 'secret12')).toBeNull();
    expect(valueProblem(password, 'secret123')).toBe('too_long');
    expect(valueProblem(password, 'ääääa')).toBe('too_long');
    expect(valueProblem(password, 'a\tb')).toBe('control');
    expect(valueProblem(mode, 'anything')).toBeNull();
  });
});

describe('changesOf', () => {
  it('sends what changed, and a secret only once typed', () => {
    const settings = [brightness, password, mode];
    expect(changesOf(settings, { brightness: '60', wifi_password: '', mode: 'a' })).toEqual({});
    expect(changesOf(settings, { brightness: '80', wifi_password: 'pw', mode: 'a' })).toEqual({
      brightness: '80',
      wifi_password: 'pw',
    });
  });
});

describe('clearing a secret', () => {
  it('sends it empty, only while one is stored', () => {
    const stored = setting({ ...password, empty: false });
    expect(changesOf([stored], { wifi_password: '' }, ['wifi_password'])).toEqual({
      wifi_password: '',
    });
    expect(changesOf([stored], { wifi_password: 'typed' }, ['wifi_password'])).toEqual({
      wifi_password: '',
    });
    expect(changesOf([password], { wifi_password: '' }, ['wifi_password'])).toEqual({});
  });
});

describe('stillCleared', () => {
  it('forgets a secret that is no longer stored', () => {
    const stored = setting({ ...password, empty: false });
    expect(stillCleared([stored], ['wifi_password'])).toEqual(['wifi_password']);
    expect(stillCleared([password], ['wifi_password'])).toEqual([]);
    expect(stillCleared([], ['wifi_password'])).toEqual([]);
  });
});

describe('refreshForm', () => {
  it('keeps what was edited and follows the device elsewhere', () => {
    const now = [setting({ ...brightness, value: '70' }), setting({ ...mode, value: 'b' })];
    expect(refreshForm(now, { brightness: '90', mode: 'a' }, [brightness, mode])).toEqual({
      brightness: '90',
      mode: 'b',
    });
  });
});

describe('keys and firmware', () => {
  const device = {
    update_max: null,
    bootloader: false,
    settings: [brightness],
  } as unknown as Parameters<typeof showsKeys>[0];

  it('shows keys and firmware only for what the device reports', () => {
    expect(showsKeys(device)).toBe(false);
    expect(showsFirmware(device)).toBe(false);
    expect(showsKeys({ ...device, settings: [radios] })).toBe(true);
    expect(showsFirmware({ ...device, settings: [radios] })).toBe(false);
    expect(showsKeys({ ...device, update_max: 4096 })).toBe(true);
    expect(showsFirmware({ ...device, update_max: 4096 })).toBe(true);
    expect(showsFirmware({ ...device, bootloader: true })).toBe(true);
  });

  it('reads a version from a file name', () => {
    expect(versionFromFileName('osc-esp32s3-0.3.1.bin')).toBe('0.3.1');
    expect(versionFromFileName('firmware-1.2.bin')).toBe('1.2');
    expect(versionFromFileName('firmware.bin')).toBeNull();
  });

  it('takes keys of 64 hex digits', () => {
    expect(isKey('ab'.repeat(32))).toBe(true);
    expect(isKey('AB'.repeat(32))).toBe(true);
    expect(isKey('ab'.repeat(31))).toBe(false);
    expect(isKey('zz'.repeat(32))).toBe(false);
  });
});

describe('devices found', () => {
  const found = (fields: Partial<FoundDevice>): FoundDevice => ({
    link: 'serial:COM7',
    transport: 'serial',
    port: 'COM7',
    address: null,
    uid: null,
    name: null,
    board: null,
    firmware: null,
    held: null,
    safe: null,
    profile: false,
    managed: false,
    error: null,
    ...fields,
  });

  it('names a device by its name, its uid or its link', () => {
    expect(foundDeviceName(found({ name: 'Spare', uid: '5BA2' }))).toBe('Spare');
    expect(foundDeviceName(found({ uid: '5BA2' }))).toBe('5BA2');
    expect(foundDeviceName(found({}))).toBe('serial:COM7');
  });

  it('lists the track profile device first, then USB, network and Bluetooth', () => {
    const sorted = sortFoundDevices([
      found({ link: 'ble:A1', transport: 'ble', uid: 'A1' }),
      found({ link: 'tcp:B2', transport: 'tcp', uid: 'B2' }),
      found({ link: 'serial:COM9', uid: 'C3' }),
      found({ link: 'tcp:F00D', transport: 'tcp', uid: 'F00D', profile: true }),
    ]);
    expect(sorted.map((device) => device.link)).toEqual([
      'tcp:F00D',
      'serial:COM9',
      'tcp:B2',
      'ble:A1',
    ]);
  });
});

describe('deviceNameProblem', () => {
  it('takes up to 32 bytes of UTF-8, and nothing for no name', () => {
    expect(deviceNameProblem('')).toBeNull();
    expect(deviceNameProblem('Keller Bahn')).toBeNull();
    expect(deviceNameProblem('x'.repeat(32))).toBeNull();
    expect(deviceNameProblem('x'.repeat(33))).toBe('too_long');
    // Umlauts take two bytes each.
    expect(deviceNameProblem('ü'.repeat(16))).toBeNull();
    expect(deviceNameProblem('ü'.repeat(17))).toBe('too_long');
  });

  it('refuses quotes, backslashes and control characters', () => {
    for (const name of ['a"b', 'a\\b', 'a\nb', 'a\u007fb']) {
      expect(deviceNameProblem(name)).toBe('bad_chars');
    }
  });

  it('judges the name as sent, without outer spaces', () => {
    expect(deviceNameProblem(`  ${'x'.repeat(32)}  `)).toBeNull();
  });
});

describe('keyState', () => {
  const state = (key_stored: boolean, key_on_device: boolean | null) =>
    keyState({ key_stored, key_on_device });

  it('says what the device and the service each have', () => {
    expect(state(true, true)).toBe('both');
    expect(state(false, true)).toBe('device_only');
    expect(state(true, false)).toBe('stored_only');
    expect(state(false, false)).toBe('none');
  });

  it('says only what the service keeps while the device is not asked', () => {
    expect(state(true, null)).toBe('stored');
    expect(state(false, null)).toBe('not_stored');
  });
});
