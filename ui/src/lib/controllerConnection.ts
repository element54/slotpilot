// How a controller is reached, as entered in one set of fields
// (`ControllerConnectionFields.svelte`) wherever one is chosen: the track
// profile editor, the connector test and the OSRP devices page.

import type { ControllerKind, TrackController } from './api';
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

/** Every kind, in the order they are offered (a kind the API adds and this
 * misses fails the type check). */
export const connectionKinds = Object.keys({
  simulator: true,
  legacy_arduino_due: true,
  legacy_usb_box: true,
  osrp_serial: true,
  osrp_tcp: true,
  osrp_ble: true,
  rpi_gpio: true,
  adalight: true,
} satisfies Record<ConnectionKind, true>) as readonly ConnectionKind[];

/** The kinds offered where a device is chosen, in their order: the
 * Raspberry Pi's own pins only if the service runs on one (`onPi`), or if
 * they are `chosen` already, e.g. in a track profile made elsewhere. */
export function offeredKinds(onPi: boolean, chosen: ConnectionKind | null): ConnectionKind[] {
  return connectionKinds.filter((kind) => kind !== 'rpi_gpio' || onPi || chosen === 'rpi_gpio');
}

/** The kinds the connector test can test: all but the LED light, whose
 * lamps the track test lights. */
export const testKinds = connectionKinds.filter((kind) => kind !== 'adalight');

/** The kinds that speak OSRP, in the order they are offered. */
export const osrpKinds = connectionKinds.filter(isOsrp);

/** The highest number a USB box can have. */
export const MAX_BOX_NUMBER = 255;

/** The fields of a connection; only those of its kind count. */
export interface ConnectionForm extends TcpTargetForm {
  kind: ConnectionKind;
  port: string;
  /** `null`: the only box plugged in. */
  boxNumber: number | null;
}

/** Whether the controller is found by its serial port. */
export function hasPort(kind: ConnectionKind): boolean {
  return kind === 'legacy_arduino_due' || kind === 'osrp_serial' || kind === 'adalight';
}

/** Whether a box number is one a USB box can have (`null`: any box). */
export function validBoxNumber(box: number | null): boolean {
  return box === null || (Number.isInteger(box) && box >= 1 && box <= MAX_BOX_NUMBER);
}

/** Whether the fields of the chosen kind name a controller. */
export function connectionValid(form: ConnectionForm): boolean {
  switch (form.kind) {
    case 'simulator':
    case 'rpi_gpio':
      return true;
    case 'legacy_usb_box':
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
 * (an OSRP device's watchdog time, what the simulator plays, the speed
 * of an LED light). */
export function controllerFile(form: ConnectionForm): TrackController {
  switch (form.kind) {
    case 'simulator':
      return { kind: 'simulator' };
    case 'rpi_gpio':
      return { kind: 'rpi_gpio' };
    case 'legacy_arduino_due':
      return { kind: 'legacy_arduino_due', port: form.port.trim() };
    case 'osrp_serial':
      return { kind: 'osrp_serial', port: form.port.trim() };
    case 'osrp_tcp':
      return { kind: 'osrp_tcp', ...tcpTarget(form) };
    case 'osrp_ble':
      return { kind: 'osrp_ble', uid: form.uid.trim().toUpperCase() };
    case 'adalight':
      return { kind: 'adalight', port: form.port.trim() };
    case 'legacy_usb_box':
      return {
        kind: 'legacy_usb_box',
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
