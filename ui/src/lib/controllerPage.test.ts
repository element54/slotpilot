import { describe, expect, it } from 'vitest';
import type { ControllerSetting } from './api';
import {
  changesOf,
  chosen,
  formValue,
  groupSettings,
  lockedBecause,
  refreshForm,
  stillCleared,
  toggled,
  valueProblem,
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
  const free = { role: 'race_control' as const, mayChange: true, transport: 'serial' };

  it('locks protected settings and types it does not know for everyone', () => {
    expect(lockedBecause(radios, { ...free, role: 'admin' })).toBe('protected');
    expect(lockedBecause(setting({ type: 'unknown', type_name: 'rgb' }), free)).toBe('unknown');
  });

  it('sends secrets only over a serial link or Bluetooth LE', () => {
    expect(lockedBecause(password, free)).toBeNull();
    expect(lockedBecause(password, { ...free, transport: 'ble' })).toBeNull();
    expect(lockedBecause(password, { ...free, transport: 'tcp' })).toBe('insecure');
  });

  it('lets race control and administrators change settings outside a run', () => {
    expect(lockedBecause(brightness, free)).toBeNull();
    expect(lockedBecause(brightness, { ...free, role: null })).toBe('role');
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
