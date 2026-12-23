import { describe, expect, it } from 'vitest';
import { ApiError, type ControllerSetting, type FoundDevice } from './api';
import {
  changesOf,
  chosen,
  formValue,
  groupSettings,
  lockedBecause,
  sortFoundDevices,
  refreshForm,
  showsFirmware,
  takesUpdate,
  updatesHere,
  versionFromFileName,
  stillCleared,
  toggled,
  valueProblem,
  deviceNameProblem,
  nameFailureText,
} from './controllerPage';
import { translate, type Language, type MessageKey, type Params } from './i18n';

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
  const free = { mayChange: true };

  it('locks types it does not know', () => {
    expect(lockedBecause(setting({ type: 'unknown', type_name: 'rgb' }), free)).toBe('unknown');
  });

  it('sends secrets over any link', () => {
    expect(lockedBecause(password, free)).toBeNull();
    expect(lockedBecause(radios, free)).toBeNull();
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

describe('firmware', () => {
  const device = {
    update_max: null,
    transport: 'serial',
    settings: [brightness],
  } as unknown as Parameters<typeof showsFirmware>[0];

  it('shows the firmware only for a device that can be updated', () => {
    expect(showsFirmware(device)).toBe(false);
    expect(showsFirmware({ ...device, update_max: 4096 })).toBe(true);
  });

  it('updates only over a serial link', () => {
    expect(updatesHere({ ...device, update_max: 4096 })).toBe(true);
    expect(updatesHere({ ...device, update_max: 4096, transport: 'tcp' })).toBe(false);
    expect(updatesHere({ ...device, update_max: 4096, transport: 'ble' })).toBe(false);
    expect(updatesHere(device)).toBe(false);
  });

  it('takes an update only where the service would', () => {
    const here = {
      ...device,
      update_max: 4096,
      trial: false,
      foreign_cfg: false,
    } as Parameters<typeof takesUpdate>[0];
    const check = {
      fits: true,
      board_matches: true,
      image: { old_osrp: false, update_image: true, board: 'waveshare-s3-eth' },
    } as unknown as Parameters<typeof takesUpdate>[1];
    expect(takesUpdate(here, check)).toBe(true);
    expect(takesUpdate({ ...here, transport: 'tcp' }, check)).toBe(false);
    expect(takesUpdate({ ...here, trial: true }, check)).toBe(false);
    // Another program's configuration is left as it is: no update.
    expect(takesUpdate({ ...here, foreign_cfg: true }, check)).toBe(false);
    expect(takesUpdate(here, { ...check, fits: false })).toBe(false);
    expect(takesUpdate(here, { ...check, image: { ...check.image, old_osrp: true } })).toBe(false);
    expect(takesUpdate(here, { ...check, image: { ...check.image, update_image: false } })).toBe(
      false,
    );
    // Another board by the image mark is refused, another chip only warned of.
    expect(takesUpdate(here, { ...check, board_matches: false })).toBe(false);
    expect(
      takesUpdate(here, { ...check, board_matches: false, image: { ...check.image, board: null } }),
    ).toBe(true);
  });

  it('reads a version from a file name', () => {
    expect(versionFromFileName('osc-esp32s3-0.3.1.bin')).toBe('0.3.1');
    expect(versionFromFileName('firmware-1.2.bin')).toBe('1.2');
    expect(versionFromFileName('firmware.bin')).toBeNull();
  });
});

describe('devices found', () => {
  const found = (fields: Partial<FoundDevice>): FoundDevice => ({
    link: 'serial:COM7',
    transport: 'serial',
    port: 'COM7',
    usb: null,
    address: null,
    uid: null,
    name: null,
    board: null,
    firmware: null,
    proto: null,
    profile: false,
    managed: false,
    updating: false,
    profile_device: null,
    profile_name: null,
    ...fields,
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

describe('nameFailureText', () => {
  const text = (code: ApiError['code'], language: Language) =>
    nameFailureText(
      new ApiError(code),
      (key: MessageKey, params?: Params) => translate(language, key, params),
      () => {},
    );

  it('says when the device stores no name', () => {
    expect(text('unsupported', 'en')).toBe('This controller cannot store a name.');
    expect(text('unsupported', 'de')).toBe('Diese Zentrale kann keinen Namen speichern.');
  });

  it('says what a name may be, and other failures as everywhere', () => {
    expect(text('invalid_device_name', 'en')).toContain('at most 32 bytes');
    expect(text('invalid_device_name', 'de')).toContain('höchstens 32 Byte');
    expect(text('not_in_setup', 'en')).toBe(translate('en', 'api_error.not_in_setup'));
  });
});
