// The lists of the combo boxes that name an OSRP device (OsrpTcpFields,
// OsrpBleFields) or a Carrera Control Unit (CarreraCuBleFields): the
// devices found on the network or nearby, as entries to pick, narrowed to
// what was typed.

import type { BleDevice, CarreraCuSearch, OsrpDevice } from './api';

type CarreraCuFound = CarreraCuSearch['devices'][number];
import type { ComboOption } from './combo';
import { OSRP_TCP_PORT, deviceAddress } from './osrp';

/** `name · uid · board`, leaving out what the device does not say. */
function title(device: { name: string | null; uid: string; board?: string | null }): string {
  return [device.name, device.uid, device.board ?? null]
    .filter((part) => part !== null)
    .join(' · ');
}

/** The options whose text or detail contains `query` (any case), each
 * value once (the first). */
function narrow(options: ComboOption[], query: string): ComboOption[] {
  const wanted = query.trim().toLowerCase();
  const seen = new Set<string>();
  return options.filter((option) => {
    if (seen.has(option.value)) return false;
    seen.add(option.value);
    return `${option.text} ${option.detail ?? ''}`.toLowerCase().includes(wanted);
  });
}

/** The devices found on the network to pick by uid: name, uid and board,
 * where the device is and its firmware below. */
export function tcpUidOptions(devices: OsrpDevice[], query: string): ComboOption[] {
  return narrow(
    devices.map((device) => ({
      value: device.uid,
      text: title(device),
      detail: [deviceAddress(device), device.firmware].filter((part) => part !== null).join(' · '),
    })),
    query,
  );
}

/** The host names and addresses of the devices found on the network, the
 * device's name and uid below (and its port unless the usual one). */
export function tcpHostOptions(devices: OsrpDevice[], query: string): ComboOption[] {
  return narrow(
    devices.flatMap((device) => {
      const detail = [
        device.name,
        device.uid,
        device.port === OSRP_TCP_PORT ? null : `port ${device.port}`,
      ]
        .filter((part) => part !== null)
        .join(' · ');
      return [device.host, ...device.addresses].map((host) => ({
        value: host,
        text: host,
        detail,
      }));
    }),
    query,
  );
}

/** The port of the device found at `host` (a host name or address), or
 * `null` for the usual port or no such device. */
export function hostPort(devices: OsrpDevice[], host: string): number | null {
  const device = devices.find((each) => each.host === host || each.addresses.includes(host));
  return device === undefined || device.port === OSRP_TCP_PORT ? null : device.port;
}

/** The devices found nearby over Bluetooth LE that have a uid, to pick:
 * name and uid, how the search knows it (`reached`) below. */
export function bleUidOptions(
  devices: BleDevice[],
  query: string,
  reached: (how: BleDevice['reached']) => string,
): ComboOption[] {
  return narrow(
    devices.flatMap((device) =>
      device.uid === null
        ? []
        : [
            {
              value: device.uid,
              text: title({ ...device, uid: device.uid }),
              detail: reached(device.reached),
            },
          ],
    ),
    query,
  );
}

/** The Carrera Control Units found nearby over Bluetooth LE, to pick by
 * their address: the address, the advertised name below. */
export function cuAddressOptions(devices: CarreraCuFound[], query: string): ComboOption[] {
  return narrow(
    devices.map((device) => ({
      value: device.address,
      text: device.address,
      ...(device.name === null ? {} : { detail: device.name }),
    })),
    query,
  );
}
