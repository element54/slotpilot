import { describe, expect, it } from 'vitest';
import type { ControllerSetting } from './api';
import { type MessageKey, translate } from './i18n';
import { choiceLabel, groupLabel, settingHelp, settingLabel } from './oscSettings';

function setting(fields: Partial<ControllerSetting>): ControllerSetting {
  return {
    key: 'brightness',
    type: 'int',
    type_name: 'int',
    min: 0,
    max: 100,
    step: 1,
    unit: null,
    values: [],
    value: '50',
    empty: null,
    auth: false,
    restart: false,
    pending: false,
    group: null,
    label: 'LED brightness',
    help: 'How bright the LED is',
    ...fields,
  };
}

const de = (key: MessageKey) => translate('de', key);
const en = (key: MessageKey) => translate('en', key);

const radios = setting({
  key: 'radios',
  type: 'set',
  type_name: 'set',
  values: ['wifi', 'ble'],
  value: 'wifi,ble',
  group: 'Radio',
  label: 'Radios',
  help: 'Radios to use; USB always works',
});

describe('settings of OSC', () => {
  it('shows the keys OSC offers in the language of the UI', () => {
    expect(settingLabel(radios, de)).toBe('Funkwege');
    expect(settingLabel(radios, en)).toBe('Radios');
    expect(settingHelp(radios, de)).toContain('USB');
    expect(choiceLabel(radios, 'wifi', de)).toBe('WLAN');
    expect(choiceLabel(radios, 'ble', de)).toBe('Bluetooth LE');
    expect(groupLabel('Radio', de)).toBe('Funk');
    expect(groupLabel('Ethernet', de)).toBe('Netzwerkkabel (Ethernet)');
    for (const key of ['wifi_ssid', 'wifi_password', 'eth_address', 'eth_netmask', 'eth_gateway']) {
      const text = setting({ key, type: 'text', label: 'English', help: 'English help' });
      expect(settingLabel(text, de)).not.toBe('English');
      expect(settingHelp(text, de)).not.toBe('English help');
    }
  });

  it('keeps the device English words for anything else', () => {
    const brightness = setting({ group: 'Lamp' });
    expect(settingLabel(brightness, de)).toBe('LED brightness');
    expect(settingHelp(brightness, de)).toBe('How bright the LED is');
    expect(groupLabel('Lamp', de)).toBe('Lamp');
    expect(choiceLabel(radios, 'lora', de)).toBe('lora');
    expect(settingLabel(setting({ key: 'constructor', label: 'Odd' }), de)).toBe('Odd');
    expect(choiceLabel(radios, 'toString', de)).toBe('toString');
  });

  it('shows no help where the device gives none', () => {
    expect(settingHelp({ ...radios, help: null }, de)).toBeNull();
  });
});
