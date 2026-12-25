// How a controller is reached, as entered in one set of fields
// (`ControllerConnectionFields.svelte`) wherever one is chosen: the track
// profile editor, the connector test and the OSRP devices page.

import type { ControllerKind, TrackConnectionFile, TrackController } from './api';
import type { MessageKey } from './i18n';
import {
  OSRP_TCP_PORT,
  isOsrp,
  tcpTarget,
  tcpTargetValid,
  validUid,
  type TcpTargetForm,
} from './osrp';

/** The kinds of controller a connection can be entered for. */
export type ConnectionKind = ControllerKind;

/** A device's connection as the service names it today: the kinds
 * `legacy_arduino_due` and `legacy_usb_box`, as versions up to 0.2.0 called
 * them, become the new ones. The service gives only those, but a file or an
 * address kept from before may still hold the old ones. */
export function currentConnection(connection: TrackConnectionFile): TrackController {
  switch (connection.kind) {
    case 'legacy_arduino_due':
      return { ...connection, kind: 'cockpitxp_arduino_due' };
    case 'legacy_usb_box':
      return { ...connection, kind: 'cockpitxp_usb_box' };
    default:
      return connection;
  }
}

/** Every kind, in the order they are offered, and whether it is offered
 * (a kind the API adds and this misses fails the type check). */
const KINDS = {
  simulator: true,
  cockpitxp_arduino_due: true,
  cockpitxp_usb_box: true,
  osrp_serial: true,
  osrp_tcp: true,
  osrp_ble: true,
  rpi_gpio: true,
  adalight: true,
  carrera_cu_serial: true,
  carrera_cu_ble: true,
  bepfe: true,
} satisfies Record<ConnectionKind, boolean>;

/** The kinds offered, in their order. */
export const connectionKinds: readonly ConnectionKind[] = (
  Object.keys(KINDS) as ConnectionKind[]
).filter((kind) => KINDS[kind]);

/** The kinds offered where a device is chosen, in their order: the
 * Raspberry Pi's own pins only if the service runs on one (`onPi`), or if
 * they are `chosen` already, e.g. in a track profile made elsewhere; a kind
 * not offered yet only if it is `chosen`. */
export function offeredKinds(onPi: boolean, chosen: ConnectionKind | null): ConnectionKind[] {
  const offered = connectionKinds.filter(
    (kind) => kind !== 'rpi_gpio' || onPi || chosen === 'rpi_gpio',
  );
  return chosen !== null && !offered.includes(chosen) && !KINDS[chosen]
    ? [...offered, chosen]
    : offered;
}

/** The kinds the connector test can test: all but the LED light, whose
 * lamps the track test lights. */
export const testKinds = connectionKinds.filter((kind) => kind !== 'adalight');

/** Whether the kind is a Carrera Digital Control Unit, on its cable or over
 * Bluetooth LE: always the main device, without pins. */
export function isCarreraCu(kind: ConnectionKind): boolean {
  return kind === 'carrera_cu_serial' || kind === 'carrera_cu_ble';
}

/** The hint that the kind was not tried on a real device or track yet, or
 * `null` for the others. */
export function untriedKey(kind: ConnectionKind): MessageKey | null {
  if (kind === 'cockpitxp_arduino_due') return 'profiles.cockpitxp_arduino_due.untried';
  if (kind === 'bepfe') return 'profiles.bepfe.untried';
  return isCarreraCu(kind) ? 'profiles.carrera_cu.untried' : null;
}

/** Whose devices each kind connects, for the notice that SlotPilot has
 * nothing to do with them; `null` where no maker is named (a kind the API
 * adds and this misses fails the type check). */
const MAKERS = {
  simulator: null,
  cockpitxp_arduino_due: 'profiles.maker.cockpitxp',
  cockpitxp_usb_box: 'profiles.maker.cockpitxp',
  osrp_serial: null,
  osrp_tcp: null,
  osrp_ble: null,
  rpi_gpio: null,
  adalight: null,
  carrera_cu_serial: 'profiles.maker.carrera',
  carrera_cu_ble: 'profiles.maker.carrera',
  bepfe: 'profiles.maker.bepfe',
} satisfies Record<ConnectionKind, MessageKey | null>;

/** The maker the notice of independence names for the kind, as
 * `profiles.independent` takes it, or `null` for no notice. */
export function makerKey(kind: ConnectionKind): MessageKey | null {
  return MAKERS[kind];
}

/** The kinds that speak OSRP, in the order they are offered. */
export const osrpKinds = connectionKinds.filter(isOsrp);

/** The highest number a USB box can have. */
export const MAX_BOX_NUMBER = 255;

type BepfeConnection = Extract<TrackController, { kind: 'bepfe' }>;
/** How a Bepfe-Impulselektronik switches its relays. */
export type BepfeRelays = NonNullable<BepfeConnection['relays']>;
/** The start lights that may be plugged into a Bepfe-Impulselektronik. */
export type BepfeLight = NonNullable<BepfeConnection['start_light']>;

/** Both choices, in the order they are offered (a value the API adds and
 * this misses fails the type check). */
export const BEPFE_RELAYS = Object.keys({
  standard: true,
  classic: true,
} satisfies Record<BepfeRelays, true>) as BepfeRelays[];
export const BEPFE_LIGHTS = Object.keys({
  five_reds: true,
  four_reds_green: true,
  red_green: true,
} satisfies Record<BepfeLight, true>) as BepfeLight[];

/** The fields of a connection; only those of its kind count. */
export interface ConnectionForm extends TcpTargetForm {
  kind: ConnectionKind;
  port: string;
  /** `null`: the only box plugged in. */
  boxNumber: number | null;
  /** A Control Unit's Bluetooth address (on macOS the system's id of it);
   * empty: the first one found. */
  address: string;
  /** How a Bepfe-Impulselektronik's relays are switched, and the start light
   * plugged into it (`null`: none). */
  bepfeRelays: BepfeRelays;
  bepfeLight: BepfeLight | null;
}

/** Whether the controller is found by its serial port. */
export function hasPort(kind: ConnectionKind): boolean {
  return (
    kind === 'cockpitxp_arduino_due' ||
    kind === 'osrp_serial' ||
    kind === 'adalight' ||
    kind === 'carrera_cu_serial' ||
    kind === 'bepfe'
  );
}

/** Whether a box number is one a USB box can have (`null`: any box). */
export function validBoxNumber(box: number | null): boolean {
  return box === null || (Number.isInteger(box) && box >= 1 && box <= MAX_BOX_NUMBER);
}

/** Whether a Control Unit's Bluetooth address may be the one typed: empty
 * (the first one found) or without spaces inside. */
export function validCuAddress(address: string): boolean {
  return !/\s/.test(address.trim());
}

/** Whether the fields of the chosen kind name a controller. */
export function connectionValid(form: ConnectionForm): boolean {
  switch (form.kind) {
    case 'simulator':
    case 'rpi_gpio':
      return true;
    case 'carrera_cu_ble':
      return validCuAddress(form.address);
    case 'cockpitxp_usb_box':
      return validBoxNumber(form.boxNumber);
    case 'osrp_tcp':
      return tcpTargetValid(form);
    case 'osrp_ble':
      return validUid(form.uid);
    default:
      return form.port.trim() !== '';
  }
}

/** The controller as a track profile names it (its `controller`), from
 * the fields of the chosen kind; without what only a track profile sets
 * (what the simulator plays, the speed of an LED light). */
export function controllerFile(form: ConnectionForm): TrackController {
  switch (form.kind) {
    case 'simulator':
      return { kind: 'simulator' };
    case 'rpi_gpio':
      return { kind: 'rpi_gpio' };
    case 'cockpitxp_arduino_due':
      return { kind: 'cockpitxp_arduino_due', port: form.port.trim() };
    case 'osrp_serial':
      return { kind: 'osrp_serial', port: form.port.trim() };
    case 'osrp_tcp':
      return { kind: 'osrp_tcp', ...tcpTarget(form) };
    case 'osrp_ble':
      return { kind: 'osrp_ble', uid: form.uid.trim().toUpperCase() };
    case 'adalight':
      return { kind: 'adalight', port: form.port.trim() };
    case 'carrera_cu_serial':
      return { kind: 'carrera_cu_serial', port: form.port.trim() };
    case 'bepfe':
      return {
        kind: 'bepfe',
        port: form.port.trim(),
        ...(form.bepfeRelays === 'standard' ? {} : { relays: form.bepfeRelays }),
        ...(form.bepfeLight === null ? {} : { start_light: form.bepfeLight }),
      };
    case 'carrera_cu_ble': {
      const address = form.address.trim();
      return { kind: 'carrera_cu_ble', ...(address === '' ? {} : { address }) };
    }
    case 'cockpitxp_usb_box':
      return {
        kind: 'cockpitxp_usb_box',
        ...(form.boxNumber === null ? {} : { box_number: form.boxNumber }),
      };
  }
}

/** How the service names the OSRP device the fields name (its `link`:
 * `serial:<port>`, `tcp:<uid>`, `tcp:<host>:<port>`, `ble:<uid>`), or
 * `null` for another kind or fields that name none. */
export function deviceLink(form: ConnectionForm): string | null {
  if (!isOsrp(form.kind) || !connectionValid(form)) return null;
  switch (form.kind) {
    case 'osrp_serial':
      return `serial:${form.port.trim()}`;
    case 'osrp_ble':
      return `ble:${form.uid.trim().toUpperCase()}`;
    case 'osrp_tcp': {
      if (form.tcpBy === 'uid') return `tcp:${form.uid.trim().toUpperCase()}`;
      const host = form.host.trim().replace(/^\[(.*)\]$/, '$1');
      const shown = host.includes(':') ? `[${host}]` : host;
      return `tcp:${shown}:${form.tcpPort ?? OSRP_TCP_PORT}`;
    }
  }
}
