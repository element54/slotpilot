// Choosing a device's pin in the track profile editor: the pins a field
// offers in its list, per device and over all devices as "device · pin",
// narrowed while typing, and the pin a typed text stands for (a number, or
// a name the device gives a pin, after the device's name or not).

import type { ConnectionKind } from './controllerConnection';
import { isOsrp } from './osrp';
import { gpioLabel, RPI_GPIO_FIRST, RPI_GPIO_LAST } from './rpiGpio';
import { knownPinLabel, numbersPinsApart, type PinDirection } from './pinNames';
import { hasLevels, pinLimits, type SeenDevicePins, type TrackForm } from './profiles';
import type { PinName } from './wiring';

/** A pin a field offers: its number and the device's name for it, if
 * the controller names its pins. */
export interface PinOption {
  number: number;
  label: string | null;
}

/** The pins a field for an input or output offers: those the device
 * named for that direction when it was last connected (an OSRP device's
 * with their names, a Cockpit-XP Arduino Due's with those of the Arduino, a
 * USB box's numbers alone); without them, nothing for an OSRP device
 * (nobody knows which it has) and the numbers 1 to the limit for a
 * Cockpit-XP controller, with the names known all the same; the
 * Raspberry Pi's pins, always the same, whether seen or not; nothing for
 * the simulator and an LED light, nor for a direction the device has no
 * pin for. */
export function pinOptions(
  controller: ConnectionKind,
  pins: PinName[],
  use: PinDirection,
): PinOption[] | null {
  if (controller === 'simulator' || controller === 'adalight') return null;
  if (controller === 'rpi_gpio') {
    return Array.from({ length: RPI_GPIO_LAST - RPI_GPIO_FIRST + 1 }, (_, index) => ({
      number: RPI_GPIO_FIRST + index,
      label: gpioLabel(RPI_GPIO_FIRST + index),
    }));
  }
  const option = (number: number): PinOption => ({
    number,
    label: knownPinLabel(controller, pins, number, use),
  });
  const known = pins
    .filter((pin) => pin[use])
    .map((pin) => option(pin.number))
    .sort((a, b) => a.number - b.number);
  if (isOsrp(controller)) return known.length > 0 ? known : null;
  if (pins.length > 0) return known.length > 0 ? known : null;
  return Array.from({ length: pinLimits(controller)[use] }, (_, index) => option(index + 1));
}

/** How the list shows a pin: `4 · DI1`, or the number alone. */
export function pinOptionText(option: PinOption): string {
  return option.label === null ? String(option.number) : `${option.number} · ${option.label}`;
}

/** The pins whose number begins with what was typed or whose name holds
 * it (in any case); all of them while nothing is typed. */
export function matchingPins(options: PinOption[], typed: string): PinOption[] {
  const query = typed.trim().toLowerCase();
  if (query === '') return options;
  return options.filter(
    (option) =>
      String(option.number).startsWith(query) ||
      (option.label !== null && option.label.toLowerCase().includes(query)),
  );
}

/** A text for comparing: in any case, and with or without spaces around
 * its `·`. */
const folded = (text: string) => text.toLowerCase().replace(/\s*·\s*/g, '·');

/** The pin a field's text stands for: `null` while empty, a whole
 * number as it is (the limits are checked with the profile), else the
 * pin of the list with that name in any case, alone or after its number
 * as the list shows it; `NaN` for text that names no pin. */
export function pinFromText(text: string, options: PinOption[] | null): number | null {
  const typed = text.trim();
  if (typed === '') return null;
  if (/^\d+$/.test(typed)) return Number(typed);
  const name = folded(typed);
  const pin = options?.find(
    (option) =>
      option.label !== null &&
      (folded(option.label) === name || folded(pinOptionText(option)) === name),
  );
  return pin ? pin.number : NaN;
}

/** A pin a field offers among the pins of every device: the device's id
 * and name, the pin, and how the list shows it (`device · pin`, or
 * `device · number · pin` where the name alone does not tell the number:
 * `Due · 3 · D8`). */
export interface DevicePinOption extends PinOption {
  device: string;
  deviceName: string;
  text: string;
}

/** How a field shows a device's pin: `Due · D8` with the pin's name where
 * it has one, else `Due · 4`. */
export function devicePinText(deviceName: string, option: PinOption): string {
  return `${deviceName} · ${option.label ?? option.number}`;
}

/** The pins of the direction `use` that a field offers, device by device
 * in the form's order, each as `pinOptions` gives them for that device
 * (with `seen`, the pins last seen of each device by id); devices whose
 * pins are unknown and offer no list (the simulator, an OSRP device not
 * seen yet) offer none. With `levels`, only devices whose inputs tell how
 * long they are active, as a button and a refuel sensor need. */
export function devicePinOptions(
  form: Pick<TrackForm, 'devices'>,
  seen: SeenDevicePins,
  use: PinDirection,
  levels = false,
): DevicePinOption[] {
  return form.devices.flatMap((device) => {
    if (levels && !hasLevels(device.kind)) return [];
    const name = device.name.trim() || device.id;
    const options = pinOptions(device.kind, seen[device.id]?.pins ?? [], use) ?? [];
    return options.map((option) => ({
      ...option,
      device: device.id,
      deviceName: name,
      text: numbersPinsApart(device.kind)
        ? `${name} · ${pinOptionText(option)}`
        : devicePinText(name, option),
    }));
  });
}

/** How a field shows its pin: by name (`Due · D8`), by number
 * for a pin the list does not offer (`Due · 7`), by the device's id for
 * a device the form lacks; empty for no pin or text that names none. */
export function devicePinFieldText(
  form: Pick<TrackForm, 'devices'>,
  options: DevicePinOption[],
  pin: { device: string; number: number | null },
): string {
  const { device, number } = pin;
  if (number === null || !Number.isInteger(number)) return '';
  const offered = options.find((option) => option.device === device && option.number === number);
  if (offered) return devicePinText(offered.deviceName, offered);
  const found = form.devices.find((d) => d.id === device);
  const name = found ? found.name.trim() || found.id : device;
  return devicePinText(name, { number, label: null });
}

/** The device pins whose text holds every word typed (in any case; `·`
 * counts as a space) or whose number begins with what was typed; all of
 * them while nothing is typed. */
export function matchingDevicePins(options: DevicePinOption[], typed: string): DevicePinOption[] {
  const query = typed.trim().toLowerCase();
  if (query === '') return options;
  const words = query.split(/[\s·]+/).filter((word) => word !== '');
  return options.filter((option) => {
    const text = option.text.toLowerCase();
    return String(option.number).startsWith(query) || words.every((word) => text.includes(word));
  });
}

/** The pin a field's text stands for among the pins of every device:
 * `null` while empty; `Device · pin` (the device by its name or id, in
 * any case) names a pin of that device, a pin alone (`D8`, `3 · D8`) one
 * of `device`, the field's device so far; the pin as `pinFromText` reads
 * it among that device's options (`null` for a device that offers none),
 * `NaN` for text that names no pin or no device of the form. */
export function devicePinFromText(
  text: string,
  form: Pick<TrackForm, 'devices'>,
  options: DevicePinOption[],
  device: string,
): { device: string; number: number } | null {
  const typed = text.trim();
  if (typed === '') return null;
  const at = typed.indexOf('·');
  const read = (pin: string, of: string) => {
    const own = options.filter((option) => option.device === of);
    return pinFromText(pin, own.length > 0 ? own : null) ?? NaN;
  };
  if (at >= 0) {
    const named = typed.slice(0, at).trim().toLowerCase();
    const found = form.devices.find(
      (d) => d.id === named || (d.name.trim() || d.id).toLowerCase() === named,
    );
    if (!found) return { device, number: read(typed, device) };
    return { device: found.id, number: read(typed.slice(at + 1), found.id) };
  }
  return { device, number: read(typed, device) };
}
