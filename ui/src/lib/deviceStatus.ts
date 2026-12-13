// The devices of the chosen track profile as the service reports them, as
// a dot each (race control's status line, the devices table of the track
// profile editor): its colour by the state, and the state in words for
// the tooltip and screen readers.

import type { MessageKey, Params } from './i18n';
import type { DeviceStatus } from './protocol';

/** How a device's dot looks: green (connected), yellow (connecting, under
 * test, or timed less closely than `ACCURACY_WARN_MS`), red (failed), grey
 * (not connected, as every device but the main one so far). */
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
    case 'inactive':
      return 'off';
  }
}

/** A device's state in words, with its name and, where known, how closely
 * its times are put on the main device's clock: `Due: connected (±1 ms)`. */
export function deviceLabel(
  device: Pick<DeviceStatus, 'name' | 'id' | 'state' | 'accuracy_ms'>,
  t: (key: MessageKey, params?: Params) => string,
): string {
  const state = t(`devices.state.${device.state}`);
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
