// The serial ports of the service machine as the UI shows them: each
// named as a track profile names it, with what its USB descriptors say
// below (`SerialPortInput.svelte`, the OSRP devices page). Ports are only
// listed, never opened: which device answers on one is known only once a
// connection is made.

import type { SerialPort, UsbDevice } from './api';
import type { ComboOption } from './combo';

/** A USB id as four hex digits, e.g. `2E8A`. */
const hex = (id: number) => id.toString(16).toUpperCase().padStart(4, '0');

/** What the USB device says of itself, e.g. `Raspberry Pi · Pico 2 ·
 * serial E6614103E7`; its vendor and product id where it gives neither
 * maker nor product. `serial` words the serial number. */
export function usbDetail(device: UsbDevice, serial: (number: string) => string): string {
  const named = [device.manufacturer, device.product].filter((part) => part !== null);
  return [
    ...(named.length > 0 ? named : [`USB ${hex(device.vid)}:${hex(device.pid)}`]),
    ...(device.serial_number === null ? [] : [serial(device.serial_number)]),
  ].join(' · ');
}

/** The ports to pick, in the service's order (USB first), each with what
 * its USB descriptors say below where the system tells. */
export function serialPortOptions(
  ports: readonly SerialPort[],
  serial: (number: string) => string,
): ComboOption[] {
  return ports.map((port) => ({
    value: port.name,
    text: port.name,
    ...(port.device === null ? {} : { detail: usbDetail(port.device, serial) }),
  }));
}
