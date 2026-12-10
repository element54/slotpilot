// OSRP devices on the network: how a device found is named and where it
// is, and whether the fields that name one make sense.

import type { OsrpDevice } from './api';

/** The port an OSRP device listens on unless configured otherwise. */
export const OSRP_TCP_PORT = 7350;

/** How an OSRP device on the network is named: at an address or by uid. */
export interface TcpTargetForm {
  tcpBy: 'address' | 'uid';
  host: string;
  /** `null`: the usual port. */
  tcpPort: number | null;
  uid: string;
}

/** Whether `uid` can be a device's uid: 1 to 32 hex digits. */
export function validUid(uid: string): boolean {
  return /^[0-9A-Fa-f]{1,32}$/.test(uid.trim());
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

/** Devices in the order they are listed: by name, then uid. */
export function sortDevices(devices: OsrpDevice[]): OsrpDevice[] {
  return [...devices].sort(
    (a, b) => deviceName(a).localeCompare(deviceName(b)) || a.uid.localeCompare(b.uid),
  );
}
