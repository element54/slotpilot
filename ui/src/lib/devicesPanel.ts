// What the devices table of the track profile editor (DevicesPanel.svelte)
// works out: the kinds a device may be switched to or added as, how its
// connection reads in a row, adding a device with its failure behaviour
// proposed, and the device whose settings show below the table.

import { hasPort, isCarreraCu, offeredKinds, type ConnectionKind } from './controllerConnection';
import { addDevice, hasClock, proposedOnFailure } from './devices';
import type { MessageKey, Params } from './i18n';
import { limitParams } from './limits';
import { OSRP_TCP_PORT } from './osrp';
import { MAX_DEVICES, type DeviceForm, type TrackForm } from './profiles';

/** A device's connection as the service reports it, as a dot: green
 * (connected), yellow (connecting, or connected with a warning), red
 * (failed) or grey (not connected); `label` says it in words, for the
 * tooltip and screen readers. */
export interface DeviceStatus {
  level: 'ok' | 'warn' | 'error' | 'off';
  label: string;
}

/** The status of the track's devices, by device id; a device missing has
 * none to show. */
export type DeviceStatuses = Readonly<Partial<Record<string, DeviceStatus>>>;

/** The kinds a track has at most one device of. */
const SINGLE: ReadonlySet<ConnectionKind> = new Set<ConnectionKind>(['simulator', 'rpi_gpio']);

/** Whether another device than `device` is the only one a track may have
 * of `kind`. */
function taken(
  form: Pick<TrackForm, 'devices'>,
  device: string | null,
  kind: ConnectionKind,
): boolean {
  if (isCarreraCu(kind)) {
    return form.devices.some((d) => d.id !== device && isCarreraCu(d.kind));
  }
  return SINGLE.has(kind) && form.devices.some((d) => d.id !== device && d.kind === kind);
}

/** The kinds the device with the id `device` may be switched to, in the
 * usual order: no simulator if another device is one (a track has at most
 * one), the Raspberry Pi's own pins likewise and only if the service runs
 * on one (`onPi`), and only kinds with a clock for the main device; a
 * Control Unit only for the main device and if no other device is one.
 * Its own kind is always offered. */
export function kindsFor(
  form: Pick<TrackForm, 'devices'>,
  device: string,
  onPi: boolean,
): ConnectionKind[] {
  const own = form.devices.find((d) => d.id === device);
  return offeredKinds(onPi, own?.kind ?? null).filter(
    (kind) =>
      kind === own?.kind ||
      (!taken(form, device, kind) && (own?.main === true ? hasClock(kind) : !isCarreraCu(kind))),
  );
}

/** Whether switching `device` to `kind` throws away start lights wired to
 * its outputs: an LED light is a start light of its own and has none, so
 * its file keeps only the LEDs. */
export function losesStartLights(device: DeviceForm, kind: ConnectionKind): boolean {
  return kind === 'adalight' && device.kind !== 'adalight' && device.startLights.length > 0;
}

/** The kinds a device may be added as: no simulator if the track has one,
 * the Raspberry Pi's own pins likewise and only if the service runs on one
 * (`onPi`); no Control Unit, which is only ever the main device (the main
 * device's kind is switched to one). */
export function addableKinds(form: Pick<TrackForm, 'devices'>, onPi: boolean): ConnectionKind[] {
  return offeredKinds(onPi, null).filter((kind) => !taken(form, null, kind) && !isCarreraCu(kind));
}

/** Whether another device may be added (at most `MAX_DEVICES`). */
export function canAddDevice(form: Pick<TrackForm, 'devices'>): boolean {
  return form.devices.length < MAX_DEVICES;
}

/** Whether a device may be removed: never the last one. */
export function canRemoveDevice(form: Pick<TrackForm, 'devices'>): boolean {
  return form.devices.length > 1;
}

/** Adds a device of `kind` named `name` (`addDevice`) with what it should
 * do when it fails as `proposedOnFailure` proposes it (nothing is wired to
 * it yet, so pause, or only warn for an LED light); the id it got, `null`
 * if none was added (a blank name or `MAX_DEVICES` reached). */
export function addProposedDevice(
  form: TrackForm,
  kind: ConnectionKind,
  name: string,
): { form: TrackForm; id: string | null } {
  if (name.trim() === '' || !canAddDevice(form)) return { form, id: null };
  const before = new Set(form.devices.map((device) => device.id));
  const added = addDevice(form, kind, name);
  const id = added.devices.find((device) => !before.has(device.id))?.id ?? null;
  if (id === null) return { form, id: null };
  const onFailure = proposedOnFailure(added, id);
  return {
    form: {
      ...added,
      devices: added.devices.map((device) =>
        device.id === id ? { ...device, onFailure } : device,
      ),
    },
    id,
  };
}

/** How a device's connection reads in its row: the serial port, the
 * network address or uid, the box number, the Raspberry Pi's pins; `null` for the simulator and
 * for fields still empty. */
export function connectionSummary(
  device: DeviceForm,
): { text: string } | { key: MessageKey; params?: Params } | null {
  switch (device.kind) {
    case 'simulator':
      return null;
    case 'rpi_gpio':
      return {
        key: 'profiles.devices.gpio_pins',
        params: {
          rpi_gpio_first: limitParams.rpi_gpio_first,
          rpi_gpio_last: limitParams.rpi_gpio_last,
        },
      };
    case 'cockpitxp_usb_box':
      return device.boxNumber === null
        ? { key: 'profiles.box_number_auto' }
        : { key: 'profiles.devices.box', params: { number: device.boxNumber } };
    case 'osrp_ble':
      return orNull(device.uid.trim().toUpperCase());
    case 'carrera_cu_ble':
      return device.address.trim() === ''
        ? { key: 'profiles.carrera_cu.address_auto' }
        : { text: device.address.trim() };
    case 'osrp_tcp': {
      if (device.tcpBy === 'uid') return orNull(device.uid.trim().toUpperCase());
      const host = device.host.trim();
      if (host === '') return null;
      return { text: `${host}:${device.tcpPort ?? OSRP_TCP_PORT}` };
    }
  }
  return hasPort(device.kind) ? orNull(device.port.trim()) : null;
}

function orNull(text: string): { text: string } | null {
  return text === '' ? null : { text };
}

/** The device whose settings show below the table: the one chosen if it
 * is still there, else the main device, else the first. */
export function shownDevice(form: Pick<TrackForm, 'devices'>, chosen: string | null): string {
  if (chosen !== null && form.devices.some((device) => device.id === chosen)) return chosen;
  return (form.devices.find((device) => device.main) ?? form.devices[0])?.id ?? '';
}
