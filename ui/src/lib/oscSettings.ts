// The settings the OSC firmware offers, in the UI's languages. A device
// describes its settings in English (label, help, group); for the keys OSC
// is known to offer, the page shows them translated instead. Any other key,
// group or choice keeps the device's own English text.

import type { ControllerSetting } from './api';
import type { MessageKey } from './i18n';

type T = (key: MessageKey) => string;

/** What is translated of a setting OSC offers. */
interface Known {
  label: MessageKey;
  help?: MessageKey;
  /** Its choices (`enum`, `set`) by the value the device takes. */
  values?: Record<string, MessageKey>;
}

/** The settings of OSC (`radio_settings` and `ethernet_settings` in its
 * core), by key. */
const known: Record<string, Known> = {
  radios: {
    label: 'osc_setting.radios',
    help: 'osc_setting.radios.help',
    values: { wifi: 'osc_setting.radios.wifi', ble: 'osc_setting.radios.ble' },
  },
  wifi_ssid: { label: 'osc_setting.wifi_ssid', help: 'osc_setting.wifi_ssid.help' },
  wifi_password: { label: 'osc_setting.wifi_password', help: 'osc_setting.wifi_password.help' },
  eth_address: { label: 'osc_setting.eth_address', help: 'osc_setting.eth_address.help' },
  eth_netmask: { label: 'osc_setting.eth_netmask', help: 'osc_setting.eth_netmask.help' },
  eth_gateway: { label: 'osc_setting.eth_gateway', help: 'osc_setting.eth_gateway.help' },
};

/** The groups OSC puts its settings under, by their English name. */
const groups: Record<string, MessageKey> = {
  Radio: 'osc_group.radio',
  Ethernet: 'osc_group.ethernet',
};

const own = (key: string): Known | undefined =>
  Object.prototype.hasOwnProperty.call(known, key) ? known[key] : undefined;

/** What the setting is called: translated for a key OSC offers, else the
 * device's own words. */
export function settingLabel(setting: ControllerSetting, t: T): string {
  const found = own(setting.key);
  return found ? t(found.label) : setting.label;
}

/** The sentence about the setting, if any: translated for a key OSC
 * offers that the device gives help for, else the device's own words. */
export function settingHelp(setting: ControllerSetting, t: T): string | null {
  if (setting.help === null) return null;
  const found = own(setting.key);
  return found?.help ? t(found.help) : setting.help;
}

/** A choice of an `enum` or `set` setting as shown; the value itself if it
 * is not one OSC is known to offer. */
export function choiceLabel(setting: ControllerSetting, choice: string, t: T): string {
  const values = own(setting.key)?.values;
  const key =
    values && Object.prototype.hasOwnProperty.call(values, choice) ? values[choice] : undefined;
  return key ? t(key) : choice;
}

/** A group's heading: translated for one OSC uses, else as the device
 * names it. */
export function groupLabel(group: string, t: T): string {
  return Object.prototype.hasOwnProperty.call(groups, group) ? t(groups[group]) : group;
}
