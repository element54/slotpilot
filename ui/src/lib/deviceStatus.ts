// The devices of the chosen track profile as the service reports them, as
// a dot each (race control's status line, the devices table of the track
// profile editor): its colour by the state, and the state in words for
// the tooltip and screen readers; and which devices a run still waits for.

import type { MessageKey, Params } from './i18n';
import type { DeviceStatus } from './protocol';

/** How a device's dot looks: green (connected), yellow (connecting, under
 * test, its firmware being updated, its connection interrupted, or a device
 * with timing inputs whose clock is not closely matched, `clockIssue`), red (failed), grey (not connected in any other way, e.g.
 * a state this UI does not know). */
export type DeviceLevel = 'ok' | 'warn' | 'error' | 'off';

/** Beyond this many milliseconds (plus or minus) a device's times are put
 * on the main device's clock too loosely for timing, so it is warned of. */
export const ACCURACY_WARN_MS = 5;

type StateFields = 'state' | 'interruption';
type ClockFields = 'state' | 'clock' | 'timing_inputs' | 'accuracy_ms';

/** What is amiss with the clock of a connected device with timing inputs:
 * its times only to more than `ACCURACY_WARN_MS` (`loose`), its clock still
 * being matched (`syncing`), or not matched at all, its passes timed as they
 * arrive (`unsynced`); `null` for none. A device without timing inputs
 * times nothing, so its clock never matters. */
export type ClockIssue = 'loose' | 'syncing' | 'unsynced';

export function clockIssue(device: Pick<DeviceStatus, ClockFields>): ClockIssue | null {
  if (device.state !== 'connected' || !device.timing_inputs) return null;
  switch (device.clock) {
    case 'syncing':
    case 'unsynced':
      return device.clock;
    default:
      return device.accuracy_ms !== null && device.accuracy_ms > ACCURACY_WARN_MS ? 'loose' : null;
  }
}

/** Whether the connection to a device broke and the service is making it
 * again; a run goes on meanwhile, and the device still counts as connected. */
export function interrupted(device: Pick<DeviceStatus, StateFields>): boolean {
  return device.state === 'connected' && device.interruption !== null;
}

export function deviceLevel(device: Pick<DeviceStatus, StateFields | ClockFields>): DeviceLevel {
  switch (device.state) {
    case 'connected':
      return clockIssue(device) === null && !interrupted(device) ? 'ok' : 'warn';
    case 'connecting':
    case 'testing':
    case 'updating':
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
  updating: 'devices.state.updating',
};

/** A device's state in words, e.g. `Connected`; `Not connected` for a
 * state this UI does not know. */
export function deviceStateText(
  device: Pick<DeviceStatus, StateFields>,
  t: (key: MessageKey, params?: Params) => string,
): string {
  if (interrupted(device)) return t('devices.state.interrupted');
  return t(STATE_KEYS[device.state] ?? 'devices.state.off');
}

const CLOCK_KEYS: Partial<Record<string, MessageKey>> = {
  synced: 'devices.clock.synced',
  syncing: 'devices.clock.syncing',
  unsynced: 'devices.clock.unsynced',
};

/** How a connected device's clock is matched to the main device's and,
 * once it is, how closely: `Clock matched · ±2 ms`; `null` for the main
 * device, one without timing inputs and one not connected. */
export function clockText(
  device: Pick<DeviceStatus, ClockFields | 'main'>,
  t: (key: MessageKey, params?: Params) => string,
): string | null {
  const key = CLOCK_KEYS[device.clock];
  if (device.main || !device.timing_inputs || device.state !== 'connected' || key === undefined) {
    return null;
  }
  return device.accuracy_ms === null
    ? t(key)
    : `${t(key)} · ${t('devices.accuracy', { ms: device.accuracy_ms })}`;
}

/** A device's state in words, with its name and, where it matters, how its
 * clock is matched: `Box: Connected (Clock matched · ±1 ms)`. */
export function deviceLabel(
  device: Pick<DeviceStatus, 'name' | 'id' | 'main' | StateFields | ClockFields>,
  t: (key: MessageKey, params?: Params) => string,
): string {
  const state = deviceStateText(device, t);
  const clock = interrupted(device) ? null : clockText(device, t);
  return t('devices.label', {
    name: shownName(device),
    state: clock === null ? state : `${state} (${clock})`,
  });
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

/** The devices a run waits for or goes on without, by name in the list's
 * order: `blocking` those not connected that a run cannot start without
 * (the main device, those that pause the run when they fail, and those
 * whose wiring was refused), `syncing` those connected with timing inputs
 * whose clock is still being matched (as the service, a run neither starts
 * nor resumes before; while one is `running` it goes on, so none), and
 * `missing` those not connected it goes on without (those that only warn).
 * Under test or in a state this UI does not know counts as not connected. */
export function missingDevices(
  devices: readonly DeviceStatus[],
  running = false,
): { blocking: string[]; syncing: string[]; missing: string[] } {
  const absent = devices.filter((device) => device.state !== 'connected');
  return {
    blocking: absent.filter(blocksStart).map(shownName),
    syncing: running
      ? []
      : devices.filter((device) => clockIssue(device) === 'syncing').map(shownName),
    missing: absent.filter((device) => !blocksStart(device)).map(shownName),
  };
}

/** What race control says of the devices a run waits for or goes on
 * without (`missingDevices`): which keep a run from starting, which it goes
 * on without; `null` for none. A device whose firmware is being updated is
 * not among them: its own notice says that nothing starts until then
 * (`controllerNotice`), and it is not missing. */
export function missingDevicesNotices(
  devices: readonly DeviceStatus[],
  t: (key: MessageKey, params?: Params) => string,
  running = false,
): { blocking: string | null; missing: string | null } {
  const { blocking, syncing, missing } = missingDevices(
    devices.filter((device) => device.state !== 'updating'),
    running,
  );
  const waiting = [...blocking, ...syncing.map((name) => t('race.devices.syncing_name', { name }))];
  return {
    blocking:
      waiting.length === 0
        ? null
        : t(syncing.length === 0 ? 'race.devices.blocking' : 'race.devices.blocking_ready', {
            devices: waiting.join(', '),
          }),
    missing:
      missing.length === 0 ? null : t('race.devices.missing', { devices: missing.join(', ') }),
  };
}

/** Why nothing starts while the firmware of one of the `devices` is being
 * updated; `null` while none is. */
export function updatingNotice(
  devices: readonly Pick<DeviceStatus, 'state'>[],
  t: (key: MessageKey, params?: Params) => string,
): string | null {
  return devices.some((device) => device.state === 'updating') ? t('controller.updating') : null;
}

const CLOCK_NOTICE_KEYS: Record<ClockIssue, MessageKey> = {
  loose: 'race.devices.loose',
  syncing: 'race.devices.syncing',
  unsynced: 'race.devices.unsynced',
};

/** What race control warns of the devices whose times are not closely on
 * the main device's clock (`clockIssue`), one notice each. A clock still
 * being matched is warned of only while a run is `running`; otherwise the
 * start waits for it and `missingDevicesNotices` says so. */
export function clockNotices(
  devices: readonly DeviceStatus[],
  running: boolean,
  t: (key: MessageKey, params?: Params) => string,
): string[] {
  return devices.flatMap((device) => {
    const issue = clockIssue(device);
    if (issue === null || (issue === 'syncing' && !running)) return [];
    return [
      t(CLOCK_NOTICE_KEYS[issue], { device: shownName(device), ms: device.accuracy_ms ?? 0 }),
    ];
  });
}

/** What race control is warned of the devices whose track power SlotPilot
 * cannot switch off, as it goes past their relays (a Bepfe-Impulselektronik
 * whose bridge switch is on), one notice each: neither a pause nor chaos
 * stops the cars then. */
export function powerBypassNotices(
  devices: readonly Pick<DeviceStatus, 'power_bypassed' | 'name' | 'id'>[],
  t: (key: MessageKey, params?: Params) => string,
): string[] {
  return devices
    .filter((device) => device.power_bypassed === true)
    .map((device) => t('race.devices.power_bypassed', { device: shownName(device) }));
}

const CONFIG_NOTICE_KEYS: Record<NonNullable<DeviceStatus['found_config']>, MessageKey> = {
  foreign: 'race.devices.foreign_config',
  other_wiring: 'race.devices.other_wiring',
};

/** What is said of an OSRP device that held a configuration not of this
 * track profile when SlotPilot connected (another program's, or SlotPilot's
 * for other wiring), which SlotPilot replaced; `null` for none. */
export function configNotice(
  device: Pick<DeviceStatus, 'found_config' | 'name' | 'id'>,
  t: (key: MessageKey, params?: Params) => string,
): string | null {
  return device.found_config === null
    ? null
    : t(CONFIG_NOTICE_KEYS[device.found_config], { device: shownName(device) });
}
