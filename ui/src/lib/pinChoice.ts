// Choosing a controller pin in the track profile editor: the pins a field
// offers in its list, narrowed while typing, and the number a typed text
// stands for (a number, or a name the device gives a pin).

import { isOsrp } from './osrp';
import { pinLimits, type TrackForm } from './profiles';
import type { PinName } from './wiring';

/** A pin a field offers: its number and the device's name for it, if
 * the controller names its pins. */
export interface PinOption {
  number: number;
  label: string | null;
}

/** The pins a field for an input or output offers: those the device
 * named for that direction when it was last connected (an OSRP device's
 * with their names, a legacy controller's numbers alone); without them,
 * nothing for an OSRP device (nobody knows which it has) and the numbers
 * 1 to the limit for a legacy controller; nothing for the simulator,
 * nor for a direction the device has no pin for. */
export function pinOptions(
  controller: TrackForm['controller'],
  pins: PinName[],
  use: 'input' | 'output',
): PinOption[] | null {
  if (controller === 'simulator') return null;
  const known = pins
    .filter((pin) => pin[use])
    .map((pin) => ({ number: pin.number, label: pin.label === '' ? null : pin.label }))
    .sort((a, b) => a.number - b.number);
  if (isOsrp(controller)) return known.length > 0 ? known : null;
  if (pins.length > 0) return known.length > 0 ? known : null;
  return Array.from({ length: pinLimits(controller)[use] }, (_, index) => ({
    number: index + 1,
    label: null,
  }));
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

/** The pin a field's text stands for: `null` while empty, a whole
 * number as it is (the limits are checked with the profile), else the
 * pin of the list with that name in any case; `NaN` for text that names
 * no pin. */
export function pinFromText(text: string, options: PinOption[] | null): number | null {
  const typed = text.trim();
  if (typed === '') return null;
  if (/^\d+$/.test(typed)) return Number(typed);
  const name = typed.toLowerCase();
  const pin = options?.find((option) => option.label?.toLowerCase() === name);
  return pin ? pin.number : NaN;
}
