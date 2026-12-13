// The devices of the chosen track profile as the service reports them, as
// a dot each (race control's status line, the devices table of the track
// profile editor): its colour by the state, and the state in words for
// the tooltip and screen readers; and which devices a run still waits for.

import type { MessageKey, Params } from './i18n';
import type { DeviceState, DeviceStatus } from './protocol';

/** How a device's dot looks: green (connected), yellow (connecting, under
 * test, or timed less closely than `ACCURACY_WARN_MS`), red (failed), grey
 * (not connected in any other way, e.g. a state this UI does not know). */
export type DeviceLevel = 'ok' | 'warn' | 'error' | 'off';

/** Beyond this many milliseconds (plus or minus) a device's times are put
 * on the main device's clock too loosely for timing, so it is warned of. */
export const ACCURACY_WARN_MS = 5;

export function deviceLevel(device: Pick<DeviceStatus, 'state' | 'accuracy_ms'>): DeviceLevel {
  switch (device.state) {
    case 'connected':
      return device.accuracy_ms !== null && device.accuracy_ms > ACCURACY_WARN_MS ? 'warn' : 'ok';
    case 'connecting':
    case 'testing':
      return 'warn';
    case 'failed':
      return 'error';
    default:
      return 'off';
  }
}

/** The text of each state this UI knows; any other reads as not
 * connected. */
const STATE_KEYS: Partial<Record<string, MessageKey>> = {
  connecting: 'devices.state.connecting',
  connected: 'devices.state.connected',
  failed: 'devices.state.failed',
  testing: 'devices.state.testing',
};

/** A device's state in words, e.g. `Connected`; `Not connected` for a
 * state this UI does not know. */
export function deviceStateText(
  state: DeviceState,
  t: (key: MessageKey, params?: Params) => string,
): string {
  return t(STATE_KEYS[state] ?? 'devices.state.off');
}

/** A device's state in words, with its name and, where known, how closely
 * its times are put on the main device's clock: `Due: connected (±1 ms)`. */
export function deviceLabel(
  device: Pick<DeviceStatus, 'name' | 'id' | 'state' | 'accuracy_ms'>,
  t: (key: MessageKey, params?: Params) => string,
): string {
  const state = deviceStateText(device.state, t);
  const accuracy =
    device.accuracy_ms === null ? '' : ` (${t('devices.accuracy', { ms: device.accuracy_ms })})`;
  return t('devices.label', { name: device.name.trim() || device.id, state: state + accuracy });
}

/** The dots of the devices by id, for the devices table. */
export function deviceStatuses(
  devices: readonly DeviceStatus[],
  t: (key: MessageKey, params?: Params) => string,
): Record<string, { level: DeviceLevel; label: string }> {
  return Object.fromEntries(
    devices.map((device) => [
      device.id,
      { level: deviceLevel(device), label: deviceLabel(device, t) },
    ]),
  );
}

/** The name the UI shows for a device: its name, else its id. */
function shownName(device: Pick<DeviceStatus, 'name' | 'id'>): string {
  return device.name.trim() || device.id;
}

/** Whether a run cannot start or resume while `device` is not connected:
 * the main device, one that pauses the run when it fails, and one whose
 * wiring was refused. */
export function blocksStart(device: Pick<DeviceStatus, 'main' | 'on_failure' | 'error'>): boolean {
  return device.main || device.on_failure !== 'warn' || device.error === 'wiring';
}

/** The devices of the track not connected, by name in the list's order:
 * `blocking` those a run cannot start without (the main device, those
 * that pause the run when they fail, and those whose wiring was refused),
 * `missing` those it goes on without (those that only warn). Under test
 * or in a state this UI does not know counts as not connected. */
export function missingDevices(devices: readonly DeviceStatus[]): {
  blocking: string[];
  missing: string[];
} {
  const absent = devices.filter((device) => device.state !== 'connected');
  return {
    blocking: absent.filter(blocksStart).map(shownName),
    missing: absent.filter((device) => !blocksStart(device)).map(shownName),
  };
}

/** What race control says of the devices not connected (`missingDevices`):
 * which keep a run from starting, which it goes on without; `null` for
 * none. */
export function missingDevicesNotices(
  devices: readonly DeviceStatus[],
  t: (key: MessageKey, params?: Params) => string,
): { blocking: string | null; missing: string | null } {
  const { blocking, missing } = missingDevices(devices);
  return {
    blocking:
      blocking.length === 0 ? null : t('race.devices.blocking', { devices: blocking.join(', ') }),
    missing:
      missing.length === 0 ? null : t('race.devices.missing', { devices: missing.join(', ') }),
  };
}
