// The OSRP devices page: one list of every device (the track profile's
// first, then those found, then those entered by hand that this browser
// remembers), each opened at `/osrp-devices/<id>/manage`, where `id` is
// the device's link or `profile` for the track profile's device.

import type { ControllerPage, FoundDevice } from './api';
import { sortFoundDevices } from './controllerPage';
import { isOsrp } from './osrp';

/** The id of the track profile's device in the page's addresses. */
export const PROFILE_ID = 'profile';

/** How the device is reached. */
export type Transport = 'serial' | 'tcp' | 'ble';

/** A device as the list shows it. */
export interface DeviceRow {
  /** Its id in the page's addresses: `profile`, else its link. */
  id: string;
  /** Its name; `null`: none known. */
  name: string | null;
  uid: string | null;
  board: string | null;
  firmware: string | null;
  transport: Transport | null;
  /** Where it is: the port, the network address, else what its link names. */
  where: string | null;
  /** Whether a host holds it; `null`: not known. */
  held: boolean | null;
  /** The device of the chosen track profile. */
  profile: boolean;
  /** Entered by hand and remembered in this browser. */
  manual: boolean;
  /** Remembered, but not found when the list was made. */
  missing: boolean;
  /** Why it could not be asked, if so. */
  error: string | null;
}

/** The link a request about the device with `id` names (`?device=`):
 * `null` for the track profile's. */
export function linkOf(id: string): string | null {
  return id === PROFILE_ID ? null : id;
}

/** How a link reaches its device, and what it names there. */
export function parseLink(link: string): { transport: Transport; where: string } | null {
  const at = link.indexOf(':');
  if (at < 0) return null;
  const transport = link.slice(0, at);
  const where = link.slice(at + 1);
  if (where === '' || (transport !== 'serial' && transport !== 'tcp' && transport !== 'ble')) {
    return null;
  }
  return { transport, where };
}

const transports: Record<string, Transport> = {
  osrp_serial: 'serial',
  osrp_tcp: 'tcp',
  osrp_ble: 'ble',
};

/** Where this browser keeps the devices entered by hand. */
export const REMEMBERED_KEY = 'osrp-devices';

/** The links remembered, as `storeRemembered` keeps them; anything
 * unreadable counts as none. */
export function parseRemembered(stored: string | null): string[] {
  try {
    const value: unknown = JSON.parse(stored ?? '');
    if (!Array.isArray(value)) return [];
    return value.filter(
      (link, at): link is string =>
        typeof link === 'string' && parseLink(link) !== null && value.indexOf(link) === at,
    );
  } catch {
    return [];
  }
}

/** The links with `link` added (once, at the end). */
export function remember(links: readonly string[], link: string): string[] {
  return links.includes(link) ? [...links] : [...links, link];
}

/** The links without `link`. */
export function forget(links: readonly string[], link: string): string[] {
  return links.filter((each) => each !== link);
}

/** The list: the track profile's device first (if it speaks OSRP), then
 * the devices found (in `sortFoundDevices`' order, the track profile's
 * found under another name left out), then those remembered and not
 * found. */
export function deviceRows(
  page: ControllerPage | null,
  found: readonly FoundDevice[],
  remembered: readonly string[],
): DeviceRow[] {
  const rows: DeviceRow[] = [];
  if (page !== null && isOsrp(page.kind)) {
    const device = page.device;
    rows.push({
      id: PROFILE_ID,
      name: device?.name || null,
      uid: device?.uid ?? null,
      board: device?.board ?? null,
      firmware: device?.firmware ?? null,
      transport: transports[page.kind],
      where: device?.port ?? device?.address ?? null,
      held: device === null ? (page.held_elsewhere ? true : null) : true,
      profile: true,
      manual: false,
      missing: false,
      error: null,
    });
  }
  for (const device of sortFoundDevices(found)) {
    if (device.profile) continue;
    rows.push({
      id: device.link,
      name: device.name,
      uid: device.uid,
      board: device.board,
      firmware: device.firmware,
      transport: device.transport,
      where: device.port ?? device.address ?? parseLink(device.link)?.where ?? null,
      held: device.held,
      profile: false,
      manual: remembered.includes(device.link),
      missing: false,
      error: device.error,
    });
  }
  for (const link of remembered) {
    if (rows.some((row) => row.id === link)) continue;
    const parsed = parseLink(link);
    rows.push({
      id: link,
      name: null,
      uid: null,
      board: null,
      firmware: null,
      transport: parsed?.transport ?? null,
      where: parsed?.where ?? link,
      held: null,
      profile: false,
      manual: true,
      missing: true,
      error: null,
    });
  }
  return rows;
}

/** How a row is named: its name, else its uid, else where it is. */
export function rowName(row: DeviceRow): string {
  return row.name ?? row.uid ?? row.where ?? row.id;
}
