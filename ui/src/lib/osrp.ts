// OSRP devices on the network and over Bluetooth LE: how a device found
// is named and where it is, and whether the fields that name one make
// sense.

import type { BleDevice, ControllerKind, OsrpDevice } from './api';

/** The kinds of controller that speak OSRP. */
export type OsrpKind = Extract<ControllerKind, `osrp_${string}`>;

const osrpKinds = {
  osrp_serial: true,
  osrp_tcp: true,
  osrp_ble: true,
} satisfies Record<OsrpKind, true>;

/** Whether a kind of controller speaks OSRP, so it names its pins and
 * has a watchdog time. */
export function isOsrp(kind: string): kind is OsrpKind {
  return Object.hasOwn(osrpKinds, kind);
}

/** The port an OSRP device listens on unless configured otherwise; the
 * same as `OSRP_TCP_PORT` in the store (Rust), tested against the track
 * schema's `default` for it. */
export const OSRP_TCP_PORT = 7350;

/** How an OSRP device on the network is named: at an address or by uid. */
export interface TcpTargetForm {
  tcpBy: 'address' | 'uid';
  host: string;
  /** `null`: the usual port. */
  tcpPort: number | null;
  uid: string;
}

/** Whether `uid` can be a device's uid: 2 to 16 hex digits, an even number of them, as
 * `normalize_uid` in the service takes it. */
export function validUid(uid: string): boolean {
  return /^([0-9A-Fa-f]{2}){1,8}$/.test(uid.trim());
}

export function validHost(host: string): boolean {
  return /^\S+$/.test(host.trim());
}

export function validTcpPort(port: number | null): boolean {
  return port === null || (Number.isInteger(port) && port >= 1 && port <= 65535);
}

/** Whether the fields name a device. */
export function tcpTargetValid(form: TcpTargetForm): boolean {
  return form.tcpBy === 'uid'
    ? validUid(form.uid)
    : validHost(form.host) && validTcpPort(form.tcpPort);
}

/** What the service is sent for the fields: a host and port unless the
 * usual one, or the uid in upper case. */
export function tcpTarget(form: TcpTargetForm): { host: string; port?: number } | { uid: string } {
  if (form.tcpBy === 'uid') return { uid: form.uid.trim().toUpperCase() };
  return {
    host: form.host.trim(),
    ...(form.tcpPort === null || form.tcpPort === OSRP_TCP_PORT ? {} : { port: form.tcpPort }),
  };
}

/** A device's name, or its uid without one. */
export function deviceName(device: OsrpDevice): string {
  return device.name ?? `OSRP ${device.uid}`;
}

/** Where a device is, `address:port`, its host name without an address. */
export function deviceAddress(device: OsrpDevice): string {
  const address = device.addresses[0] ?? device.host;
  return `${address.includes(':') ? `[${address}]` : address}:${device.port}`;
}

/** A device found over Bluetooth LE as it is listed: its advertised name,
 * else its uid. */
export function bleDeviceName(device: BleDevice): string {
  return device.name ?? (device.uid === null ? '?' : `OSRP ${device.uid}`);
}

/** Devices found over Bluetooth LE in the order they are listed: those
 * that answered first, then by name. */
export function sortBleDevices(devices: BleDevice[]): BleDevice[] {
  return [...devices].sort(
    (a, b) =>
      Number(a.uid === null) - Number(b.uid === null) ||
      bleDeviceName(a).localeCompare(bleDeviceName(b)),
  );
}

/** Devices in the order they are listed: by name, then uid. */
export function sortDevices(devices: OsrpDevice[]): OsrpDevice[] {
  return [...devices].sort(
    (a, b) => deviceName(a).localeCompare(deviceName(b)) || a.uid.localeCompare(b.uid),
  );
}
