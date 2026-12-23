// The controller page: an OSRP device (one of the chosen track profile's,
// or one found), its settings shown as the device describes them, grouped,
// and changed in a form. The service checks the same on its side
// (controller_api.rs).

import {
  ApiError,
  failureText,
  type ControllerDevice,
  type ControllerSetting,
  type FirmwareCheck,
  type FoundDevice,
} from './api';
import type { Translate } from './i18n';
import { limits } from './limits';

/** Settings under one heading; `group` `null` for those without one. */
interface SettingGroup {
  group: string | null;
  settings: ControllerSetting[];
}

/** The settings grouped as the device asks: settings of one group
 * together, the groups in the order they first come, those without a
 * group under no heading, where the first of them comes. */
export function groupSettings(settings: ControllerSetting[]): SettingGroup[] {
  const groups: SettingGroup[] = [];
  for (const setting of settings) {
    const found = groups.find((group) => group.group === setting.group);
    if (found) found.settings.push(setting);
    else groups.push({ group: setting.group, settings: [setting] });
  }
  return groups;
}

/** Why a setting cannot be changed here, if it cannot. */
export type Locked =
  /** A type SlotPilot does not know: shown as text. */
  | 'unknown'
  /** A run is under way or the start lights count down. */
  | 'run';

/** Why `setting` cannot be changed now, or `null` if it can. Only
 * administrators see the page at all. */
export function lockedBecause(
  setting: ControllerSetting,
  context: { mayChange: boolean },
): Locked | null {
  if (setting.type === 'unknown') return 'unknown';
  if (!context.mayChange) return 'run';
  return null;
}

/** What the form holds for a setting: the value as `SET` takes it (a
 * secret: what was typed, empty for unchanged). */
export function formValue(setting: ControllerSetting): string {
  return setting.type === 'secret' ? '' : (setting.value ?? '');
}

/** The choices of a `set` value. */
export function chosen(value: string): string[] {
  return value === '' ? [] : value.split(',');
}

/** A `set` value with `choice` on or off, in the order of `values`. */
export function toggled(
  setting: ControllerSetting,
  value: string,
  choice: string,
  on: boolean,
): string {
  const now = new Set(chosen(value));
  if (on) now.add(choice);
  else now.delete(choice);
  return setting.values.filter((each) => now.has(each)).join(',');
}

/** Why a value typed is not one the setting takes, if so. */
type ValueProblem = 'range' | 'step' | 'number' | 'too_long' | 'control';

/** What is wrong with `value` for `setting`, or `null`. */
export function valueProblem(setting: ControllerSetting, value: string): ValueProblem | null {
  switch (setting.type) {
    case 'int': {
      if (!/^-?\d+$/.test(value)) return 'number';
      const number = Number(value);
      const min = setting.min ?? Number.MIN_SAFE_INTEGER;
      const max = setting.max ?? Number.MAX_SAFE_INTEGER;
      if (number < min || number > max) return 'range';
      if ((number - min) % (setting.step ?? 1) !== 0) return 'step';
      return null;
    }
    case 'text':
    case 'secret':
      // eslint-disable-next-line no-control-regex
      if (/[\u0000-\u001f\u007f]/.test(value)) return 'control';
      if (new TextEncoder().encode(value).length > (setting.max ?? 64)) return 'too_long';
      return null;
    default:
      return null;
  }
}

/** The changes the form holds against the settings: each changed value
 * by key; a secret only once something is typed, or empty if it is to be
 * cleared (`cleared`, keys of stored secrets). */
export function changesOf(
  settings: ControllerSetting[],
  form: Record<string, string>,
  cleared: readonly string[] = [],
): Record<string, string> {
  const changes: Record<string, string> = {};
  for (const setting of settings) {
    if (setting.type === 'secret' && setting.empty === false && cleared.includes(setting.key)) {
      changes[setting.key] = '';
      continue;
    }
    const value = form[setting.key];
    if (value === undefined) continue;
    if (setting.type === 'secret' ? value !== '' : value !== formValue(setting)) {
      changes[setting.key] = value;
    }
  }
  return changes;
}

/** The form after the settings were read again: what was changed and
 * still differs is kept, everything else follows the device. */
export function refreshForm(
  settings: ControllerSetting[],
  form: Record<string, string>,
  previous: ControllerSetting[],
): Record<string, string> {
  const next: Record<string, string> = {};
  for (const setting of settings) {
    const before = previous.find((each) => each.key === setting.key);
    const typed = form[setting.key];
    const edited = before !== undefined && typed !== undefined && typed !== formValue(before);
    next[setting.key] = edited ? typed : formValue(setting);
  }
  return next;
}

/** The secrets still to clear: only those the device still has stored, so
 * that one cleared meanwhile (or not stored any more) is no longer ticked. */
export function stillCleared(settings: ControllerSetting[], cleared: readonly string[]): string[] {
  return cleared.filter((key) =>
    settings.some((setting) => setting.key === key && setting.empty === false),
  );
}

/** Whether the page shows the firmware part: the device can be updated
 * (over USB only, which the part says while it is reached otherwise). */
export function showsFirmware(device: ControllerDevice): boolean {
  return device.update_max !== null;
}

/** Whether the firmware can be updated as the device is reached now: over
 * its serial link only. */
export function updatesHere(device: ControllerDevice): boolean {
  return device.update_max !== null && device.transport === 'serial';
}

/** Whether the service takes the image checked as `check` as an update of
 * `device` (controller_api.rs): over a serial link, not while the last
 * update's firmware is on trial or another program's configuration is in
 * force, and an image that fits, speaks this OSRP, is made for the update
 * and does not name another board (another chip is only warned of). */
export function takesUpdate(device: ControllerDevice, check: FirmwareCheck): boolean {
  return (
    updatesHere(device) &&
    !device.trial &&
    !device.foreign_cfg &&
    check.fits &&
    !check.image.old_osrp &&
    check.image.update_image !== false &&
    !(check.board_matches === false && check.image.board !== null)
  );
}

/** A version in a file's name, e.g. `osc-esp32s3-0.3.1.bin` → `0.3.1`. */
export function versionFromFileName(name: string): string | null {
  return /\d+\.\d+(?:\.\d+)?(?:[-+][0-9A-Za-z.]+)?/.exec(name.replace(/\.bin$/i, ''))?.[0] ?? null;
}

/** How a device found is named: its name, else its uid, else its link. */
const name = (device: FoundDevice) => device.name ?? device.uid ?? device.link;

/** The devices found in the order people look for them: the track
 * profile's first, then by name, devices on USB before those on the
 * network and over Bluetooth LE. */
export function sortFoundDevices(devices: readonly FoundDevice[]): FoundDevice[] {
  const order = { serial: 0, tcp: 1, ble: 2 } as const;
  return [...devices].sort(
    (a, b) =>
      Number(b.profile) - Number(a.profile) ||
      order[a.transport] - order[b.transport] ||
      name(a).localeCompare(name(b)),
  );
}

/** The most bytes of UTF-8 a device takes as its name (OSRP `NAME`). */
const MAX_DEVICE_NAME_BYTES = limits.device_name_bytes;

/** Why the device would not take `name` (outer spaces dropped, as the
 * service does), or `null` if it would; empty is no name. */
export function deviceNameProblem(name: string): 'too_long' | 'bad_chars' | null {
  const trimmed = name.trim();
  // Quotes, backslashes and control characters (C0, DEL, C1).
  // eslint-disable-next-line no-control-regex
  if (/["\\\u0000-\u001f\u007f-\u009f]/.test(trimmed)) return 'bad_chars';
  if (new TextEncoder().encode(trimmed).length > MAX_DEVICE_NAME_BYTES) return 'too_long';
  return null;
}

/** Why the device did not take a name, as `failureText`: one that stores
 * no name says so (`ERR unsupported`). */
export function nameFailureText(error: unknown, t: Translate, onloginchange: () => void): string {
  if (error instanceof ApiError && error.code === 'unsupported') {
    return t('controller_page.name_unsupported');
  }
  return failureText(error, t, onloginchange);
}
