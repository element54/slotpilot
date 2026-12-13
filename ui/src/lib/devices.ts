// The devices of a track profile in the editor: their ids, made once from
// the name; which device is proposed as the main device and what a device
// should do when it fails; adding and removing devices; and the devices
// as a select offers them.

import type { ConnectionKind } from './controllerConnection';
import { trackPins } from './occupancy';
import {
  DEVICE_ID,
  MAX_DEVICES,
  hasClock,
  newDeviceForm,
  type DeviceForm,
  type OnFailure,
  type TrackFile,
  type TrackForm,
} from './profiles';

export { DEVICE_ID, MAX_DEVICES, hasClock, mainDevice } from './profiles';

/** The longest id a device may have. */
const MAX_ID_LENGTH = 32;

/** Letters a slug spells out rather than drops their marks. */
const SPELLED: Record<string, string> = { ä: 'ae', ö: 'oe', ü: 'ue', ß: 'ss' };

/** Whether `id` can be a device's id: 1 to 32 lower-case letters, digits,
 * `-` and `_`, starting with a letter or digit. */
export function validDeviceId(id: string): boolean {
  return DEVICE_ID.test(id);
}

/** An id for a device named `name`, unique against the ids `taken`: the
 * name in lower case with umlauts spelled out, other marks dropped and
 * every run of anything else one `-`, at most 32 characters; `device` for
 * a name with nothing left; a clash gets `-2`, `-3`, … Made once when the
 * device is added and kept when the name changes. */
export function deviceIdFrom(name: string, taken: Iterable<string> = []): string {
  const used = new Set(taken);
  const slug =
    name
      .toLowerCase()
      .replace(/[äöüß]/g, (letter) => SPELLED[letter])
      .normalize('NFKD')
      .replace(/[̀-ͯ]/g, '')
      .replace(/[^a-z0-9_]+/g, '-')
      .replace(/^[-_]+|-+$/g, '')
      .slice(0, MAX_ID_LENGTH)
      .replace(/-+$/, '') || 'device';
  if (!used.has(slug)) return slug;
  for (let n = 2; ; n++) {
    const suffix = `-${n}`;
    const id = `${slug.slice(0, MAX_ID_LENGTH - suffix.length).replace(/-+$/, '')}${suffix}`;
    if (!used.has(id)) return id;
  }
}

/** The device proposed as the main device: the first with a clock of its
 * own; `null` if none has one. */
export function proposedMain(devices: readonly DeviceForm[]): string | null {
  return devices.find((device) => hasClock(device.kind))?.id ?? null;
}

/** What the device with the id `device` should do when it fails, by what
 * is wired to it: pause the race if a lane's start/finish sensor, refuel
 * input, power or a chaos input is on it (a race cannot go on fairly
 * without them, nor safely without chaos), only warn if just timing
 * points, speed trap sensors or start lights are (the software start
 * lights go on) or it is an LED light, and pause while nothing is wired. */
export function proposedOnFailure(form: TrackForm, device: string): OnFailure {
  if (form.devices.some((d) => d.id === device && d.kind === 'adalight')) return 'warn';
  const purposes = trackPins(form)
    .filter((pin) => pin.device === device && pin.number !== null)
    .map((pin) => pin.purpose.kind);
  if (purposes.length === 0) return 'pause';
  const vital = [
    'sensor',
    'power',
    'chaos',
    'chaos_button',
    'refuel_sensor',
    'refuel_entry',
    'refuel_exit',
  ];
  return purposes.some((kind) => vital.includes(kind)) ? 'pause' : 'warn';
}

/** Adds a device of `kind` named `name` with an id made from the name;
 * the main device if there was none and it has a clock. Nothing beyond
 * `MAX_DEVICES`. */
export function addDevice(form: TrackForm, kind: ConnectionKind, name: string): TrackForm {
  if (form.devices.length >= MAX_DEVICES) return form;
  const id = deviceIdFrom(
    name,
    form.devices.map((device) => device.id),
  );
  const device = newDeviceForm(id, name.trim(), kind);
  const devices = [...form.devices, device];
  const main = form.devices.some((d) => d.main) ? null : proposedMain(devices);
  return {
    ...form,
    devices: devices.map((d) => (d.id === main ? { ...d, main: true } : d)),
  };
}

/** Removes the device with the id `device`, its start lights with it;
 * the last device stays. Pins still naming it are left for the problems
 * to report. If it was the main device, the proposed one takes over. */
export function removeDevice(form: TrackForm, device: string): TrackForm {
  if (form.devices.length <= 1) return form;
  const removed = form.devices.find((d) => d.id === device);
  if (!removed) return form;
  const devices = form.devices.filter((d) => d.id !== device);
  const main = removed.main ? proposedMain(devices) : null;
  return {
    ...form,
    devices: devices.map((d) => (d.id === main ? { ...d, main: true } : d)),
  };
}

/** Makes the device with the id `device` the main device, and no other;
 * nothing for a device without a clock. */
export function setMainDevice(form: TrackForm, device: string): TrackForm {
  const chosen = form.devices.find((d) => d.id === device);
  if (!chosen || !hasClock(chosen.kind)) return form;
  return { ...form, devices: form.devices.map((d) => ({ ...d, main: d.id === device })) };
}

/** A device as a select offers it: its id as the value, its name (else
 * the id) as the text. */
export interface DeviceChoice {
  id: string;
  name: string;
  main: boolean;
}

/** The devices a pin's or a light's select offers, in the form's order. */
export function deviceChoices(form: Pick<TrackForm, 'devices'>): DeviceChoice[] {
  return form.devices.map((device) => ({
    id: device.id,
    name: device.name.trim() || device.id,
    main: device.main,
  }));
}

/** The name the UI shows for the device with the id `device`: its name,
 * else the id itself (also for an id no device has). */
export function deviceName(form: Pick<TrackForm, 'devices'>, device: string): string {
  const found = form.devices.find((d) => d.id === device);
  return found ? found.name.trim() || found.id : device;
}

/** How the list of track profiles names a profile's devices: the main
 * device (else the first) by name and kind, and how many others there
 * are; `null` for a profile without devices. */
export function devicesSummary(
  file: Pick<TrackFile, 'devices'>,
): { name: string; kind: ConnectionKind; others: number } | null {
  const main = file.devices.find((device) => device.main) ?? file.devices[0];
  if (!main) return null;
  return {
    name: main.name.trim() || main.id,
    kind: main.connection.kind,
    others: file.devices.length - 1,
  };
}
