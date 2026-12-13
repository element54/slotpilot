// The OSRP devices page: one list of every device (the track profile's
// first, then those found, then those entered by hand that this browser
// remembers), each opened at `/osrp-devices/<id>/manage`, where `id` is
// the device's link: `profile:<device id>` for a device of the track
// profile.

import type { FoundDevice, Transport, UsbDevice } from './api';
import { sortFoundDevices } from './controllerPage';
import type { OsrpKind } from './osrp';

/** The id of the track profile's main device in older addresses. */
export const PROFILE_ID = 'profile';

/** How a link names a device of the track profile. */
const PROFILE_LINK = 'profile:';

/** A device as the list shows it. */
export interface DeviceRow {
  /** Its id in the page's addresses: its link. */
  id: string;
  /** Its name; `null`: none known. */
  name: string | null;
  uid: string | null;
  board: string | null;
  firmware: string | null;
  transport: Transport | null;
  /** Where it is: the port, the network address, else what its link names. */
  where: string | null;
  /** Whether a host holds it; `null`: not known, as for every device
   * found that is not opened (the list connects to none). */
  held: boolean | null;
  /** What the USB descriptors of its serial port say, if known. */
  usb: UsbDevice | null;
  /** A serial port found: whether an OSRP device answers there is known
   * only once it is opened. */
  unopened: boolean;
  /** A device of the chosen track profile. */
  profile: boolean;
  /** The name the track profile gives it, for one of its devices. */
  profileName: string | null;
  /** Entered by hand and remembered in this browser. */
  manual: boolean;
  /** Remembered, but not found when the list was made. */
  missing: boolean;
}

/** The link a request about the device with `id` names (`?device=`):
 * `null` for the track profile's main device as older addresses name it. */
export function linkOf(id: string): string | null {
  return id === PROFILE_ID ? null : id;
}

/** Whether `id` names a device of the track profile. */
export function isProfileId(id: string): boolean {
  return id === PROFILE_ID || id.startsWith(PROFILE_LINK);
}

const transports: Record<OsrpKind, Transport> = {
  osrp_serial: 'serial',
  osrp_tcp: 'tcp',
  osrp_ble: 'ble',
};

/** How a link reaches its device, and what it names there. */
export function parseLink(link: string): { transport: Transport; where: string } | null {
  const at = link.indexOf(':');
  if (at < 0) return null;
  const transport = Object.values(transports).find((known) => known === link.slice(0, at));
  const where = link.slice(at + 1);
  if (transport === undefined || where === '') return null;
  return { transport, where };
}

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

/** The list: the track profile's OSRP devices first (in its order),
 * then the devices found (in `sortFoundDevices`' order, those that are
 * the track profile's under another name left out), then those
 * remembered and not found. */
export function deviceRows(
  found: readonly FoundDevice[],
  remembered: readonly string[],
): DeviceRow[] {
  const ofProfile = found.filter((device) => device.link.startsWith(PROFILE_LINK));
  const others = sortFoundDevices(found.filter((device) => !device.profile));
  const rows: DeviceRow[] = [...ofProfile, ...others].map((device) => ({
    id: device.link,
    name: device.name,
    uid: device.uid,
    board: device.board,
    firmware: device.firmware,
    transport: device.transport,
    where:
      device.port ??
      device.address ??
      (device.profile ? null : (parseLink(device.link)?.where ?? null)),
    held: device.held,
    usb: device.usb,
    unopened: !device.profile && device.transport === 'serial' && device.uid === null,
    profile: device.profile,
    profileName: device.profile_name,
    manual: remembered.includes(device.link),
    missing: false,
  }));
  for (const link of remembered) {
    if (found.some((device) => device.link === link)) continue;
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
      usb: null,
      unopened: false,
      profile: false,
      profileName: null,
      manual: true,
      missing: true,
    });
  }
  return rows;
}

/** How a row is named: its name, else its uid, else the name the track
 * profile gives it, else where it is. */
export function rowName(row: DeviceRow): string {
  return row.name ?? row.uid ?? row.profileName ?? row.where ?? row.id;
}
