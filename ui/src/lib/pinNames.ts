// The names of a device's pins: what the device itself calls them, for the
// input or the output of a number, and what is known of a Cockpit-XP
// Arduino Due that has not told its names yet.

import file from '../../../schemas/slotpilot.cockpitxp-due-pins.json';
import type { ConnectionKind } from './controllerConnection';
import type { PinName } from './wiring';

export type PinDirection = 'input' | 'output';

/** Whether input n and output n of a device of this kind are different
 * pins with names of their own, so that a name alone does not tell the
 * number the controller and the track profile use. */
export function numbersPinsApart(kind: ConnectionKind): boolean {
  return kind === 'cockpitxp_arduino_due';
}

/** The name `pins` give the input or output `number`, if the device has
 * it and it has a name. */
export function pinLabel(pins: PinName[], number: number, use: PinDirection): string | null {
  const pin = pins.find((pin) => pin.number === number && pin[use]);
  return (pin && nameFor(pin, use)) || null;
}

/** The name of a pin of a device of the kind `kind` in a track profile,
 * with the pins last seen of it (none: never connected). A Cockpit-XP
 * Arduino Due that has not told its names (never connected, or last by an
 * older version) has those of the inputs that every variant shares. Other
 * devices' pins are one line for both directions, named also where the
 * profile uses one for what it cannot be. */
export function knownPinLabel(
  kind: ConnectionKind,
  pins: PinName[],
  number: number,
  use: PinDirection,
): string | null {
  if (numbersPinsApart(kind)) {
    const common = use === 'input' ? file.common_inputs[number - 1] : undefined;
    return pinLabel(pins, number, use) ?? common ?? null;
  }
  const pin = pins.find((pin) => pin.number === number);
  return (pin && nameFor(pin, use)) || null;
}

const nameFor = (pin: PinName, use: PinDirection) =>
  use === 'output' ? (pin.output_label ?? pin.label) : pin.label;
