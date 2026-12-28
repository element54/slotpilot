// What each pin of a track's devices is used for (the read-only
// "occupancy" of a device in the track profile editor): every input and
// output the form wires, by device, with its purposes, and whether one is
// used more than once. A power relay that only lanes share is not: they
// may share one. An input may have several purposes, which is worth a
// look but no mistake.

import { isCarreraCu } from './controllerConnection';
import type { MessageKey, Params } from './i18n';
import { lampOf, lampSlots } from './lamps';
import { knownPinLabel } from './pinNames';
import { gpioLabel } from './rpiGpio';
import type {
  ButtonAction,
  DeviceForm,
  LaneForm,
  PinForm,
  SeenDevicePins,
  TrackForm,
} from './profiles';

/** What a pin is for. Lanes, buttons (by their place in the one list),
 * start lights and their red and amber lamps count from 1; the one red of
 * a traffic light or a drag tree has no number (`null`), nor a button of
 * no lane its lane. */
export type PinPurpose =
  | {
      kind:
        | 'sensor'
        | 'power'
        | 'refuel_sensor'
        | 'refuel_entry'
        | 'refuel_exit'
        | 'trap_entry'
        | 'trap_exit';
      lane: number;
    }
  | { kind: 'timing_point'; lane: number; point: number }
  | { kind: 'button'; button: number; action: ButtonAction; lane: number | null }
  | { kind: 'light_red'; light: number; lamp: number | null }
  | { kind: 'light_amber'; light: number; lamp: number }
  | { kind: 'light_green' | 'light_yellow'; light: number };

/** A pin field of the form: the device it is on, input or output, its
 * number as the form holds it (`null`: not wired, `NaN`: text naming no
 * pin) and what it is for. */
export interface TrackPin {
  device: string;
  use: 'input' | 'output';
  number: number | null;
  purpose: PinPurpose;
}

/** The inputs of a lane's refuel point of the chosen kind. */
function refuelPins(lane: LaneForm): [PinForm, PinPurpose['kind']][] {
  switch (lane.refuel) {
    case 'sensor':
      return [[lane.refuelSensor, 'refuel_sensor']];
    case 'zone':
      return [
        [lane.refuelEntry, 'refuel_entry'],
        [lane.refuelExit, 'refuel_exit'],
      ];
    default:
      return [];
  }
}

/** Every pin field the form uses, wired or not, in the order of the form:
 * the lanes (sensor, refuel inputs of the chosen kind, timing points,
 * speed trap sensors if the trap has them, power), the buttons, then the
 * start lights device by device (the lamps of each light's type in their
 * order, `lampSlots`), each lamp on its light's device. A start button
 * has no lane, whatever the form keeps for switching back to chaos. */
export function trackPins(form: Pick<TrackForm, 'lanes' | 'buttons' | 'devices'>): TrackPin[] {
  const pins: TrackPin[] = [];
  const input = (pin: PinForm, purpose: PinPurpose) =>
    pins.push({ device: pin.device, use: 'input', number: pin.number, purpose });
  // A Control Unit as the main device times the lanes itself: they have
  // no pins, whatever the form still keeps for switching back.
  const controlUnit = form.devices.some((device) => device.main && isCarreraCu(device.kind));
  form.lanes.forEach((lane, index) => {
    if (controlUnit) return;
    const number = index + 1;
    input(lane.sensor, { kind: 'sensor', lane: number });
    for (const [pin, kind] of refuelPins(lane)) {
      input(pin, { kind, lane: number } as PinPurpose);
    }
    lane.timingPoints.forEach((pin, point) =>
      input(pin, { kind: 'timing_point', lane: number, point: point + 1 }),
    );
    if (lane.trap === 'sensors') {
      input(lane.trapEntry, { kind: 'trap_entry', lane: number });
      input(lane.trapExit, { kind: 'trap_exit', lane: number });
    }
    pins.push({
      device: lane.power.device,
      use: 'output',
      number: lane.power.number,
      purpose: { kind: 'power', lane: number },
    });
  });
  form.buttons.forEach((button, index) =>
    input(button, {
      kind: 'button',
      button: index + 1,
      action: button.action,
      lane: button.action === 'start' ? null : button.lane,
    }),
  );
  let light = 0;
  for (const device of form.devices) {
    if (device.kind === 'adalight') {
      // Its one light is of LEDs and has no pins.
      light += 1;
      continue;
    }
    for (const lights of device.startLights) {
      light += 1;
      for (const slot of lampSlots(lights.type)) {
        const purpose: PinPurpose =
          slot.color === 'red'
            ? { kind: 'light_red', light, lamp: lights.type === 'f1' ? slot.index + 1 : null }
            : slot.color === 'amber'
              ? { kind: 'light_amber', light, lamp: slot.index + 1 }
              : { kind: slot.color === 'green' ? 'light_green' : 'light_yellow', light };
        pins.push({
          device: device.id,
          use: 'output',
          number: lampOf(lights, slot)?.number ?? null,
          purpose,
        });
      }
    }
    // The light plugged into a Bepfe-Impulselektronik uses no outputs.
    if (device.kind === 'bepfe' && device.bepfeLight !== null) light += 1;
  }
  return pins;
}

/** A pin of a device in use: its number, the device's name for it if
 * known, everything it is used for, whether that is more than one thing
 * where only one is allowed (`twice`), whether it is an input with several
 * purposes (`shared`, which is allowed), and whether it is the power relay
 * of several lanes and nothing else (`sharedRelay`, which is no pin used
 * twice). */
export interface OccupiedPin {
  use: 'input' | 'output';
  number: number;
  label: string | null;
  purposes: PinPurpose[];
  twice: boolean;
  shared: boolean;
  sharedRelay: boolean;
}

/** The pins of a device in use, inputs first, each by number. */
export interface DeviceOccupancy {
  device: DeviceForm;
  pins: OccupiedPin[];
  /** Whether any pin of the device is used twice. */
  twice: boolean;
}

/** What each device's wired pins are for, device by device in the form's
 * order; pins not wired, text naming no pin and pins on a device the
 * track does not have are left out (the profile's problems report them).
 * `seen` gives the pins' names where a device's pins are known. A pin of
 * the Raspberry Pi that is both an input and an output is used twice too. */
export function occupancy(form: TrackForm, seen: SeenDevicePins = {}): DeviceOccupancy[] {
  const pins = trackPins(form);
  return form.devices.map((device) => {
    const known = seen[device.id]?.pins ?? [];
    const byPin = new Map<string, OccupiedPin>();
    for (const pin of pins) {
      if (pin.device !== device.id || pin.number === null || !Number.isInteger(pin.number)) {
        continue;
      }
      const key = `${pin.use}:${pin.number}`;
      const entry = byPin.get(key);
      if (entry) {
        entry.purposes.push(pin.purpose);
        entry.sharedRelay = entry.purposes.every((purpose) => purpose.kind === 'power');
        entry.shared = entry.use === 'input';
        entry.twice = !entry.shared && !entry.sharedRelay;
      } else {
        const label =
          device.kind === 'rpi_gpio'
            ? gpioLabel(pin.number)
            : knownPinLabel(device.kind, known, pin.number, pin.use);
        byPin.set(key, {
          use: pin.use,
          number: pin.number,
          label,
          purposes: [pin.purpose],
          twice: false,
          shared: false,
          sharedRelay: false,
        });
      }
    }
    if (device.kind === 'rpi_gpio') {
      for (const entry of byPin.values()) {
        const other = entry.use === 'input' ? 'output' : 'input';
        entry.twice ||= byPin.has(`${other}:${entry.number}`);
      }
    }
    const sorted = [...byPin.values()].sort(
      (a, b) => (a.use === b.use ? 0 : a.use === 'input' ? -1 : 1) || a.number - b.number,
    );
    return { device, pins: sorted, twice: sorted.some((pin) => pin.twice) };
  });
}

/** How the UI names what `pin` is used for, as texts of the catalogue:
 * each purpose (`purposeText`), or a power relay lanes share as one text
 * listing its lanes ("Lanes 1, 2: shared power relay"). */
export function purposeTexts(pin: OccupiedPin): { key: MessageKey; params: Params }[] {
  if (pin.sharedRelay) {
    const lanes = pin.purposes.flatMap((purpose) => ('lane' in purpose ? [purpose.lane] : []));
    return [{ key: 'profiles.occupancy.power_shared', params: { lanes: lanes.join(', ') } }];
  }
  return pin.purposes.map(purposeText);
}

/** How the UI names a purpose, as a text of the catalogue, e.g. "Lane 2:
 * start/finish sensor" or "Start light 1: red 3". */
export function purposeText(purpose: PinPurpose): { key: MessageKey; params: Params } {
  switch (purpose.kind) {
    case 'timing_point':
      return {
        key: 'profiles.occupancy.timing_point',
        params: { lane: purpose.lane, point: purpose.point },
      };
    case 'button':
      if (purpose.action === 'ready') {
        return {
          key: 'profiles.occupancy.button_ready',
          params: { button: purpose.button, lane: purpose.lane ?? '–' },
        };
      }
      return purpose.action === 'start'
        ? { key: 'profiles.occupancy.button_start', params: { button: purpose.button } }
        : purpose.lane === null
          ? { key: 'profiles.occupancy.button_chaos', params: { button: purpose.button } }
          : {
              key: 'profiles.occupancy.button_chaos_lane',
              params: { button: purpose.button, lane: purpose.lane },
            };
    case 'light_red':
      return purpose.lamp === null
        ? { key: 'profiles.occupancy.light_red_only', params: { light: purpose.light } }
        : {
            key: 'profiles.occupancy.light_red',
            params: { light: purpose.light, lamp: purpose.lamp },
          };
    case 'light_amber':
      return {
        key: 'profiles.occupancy.light_amber',
        params: { light: purpose.light, lamp: purpose.lamp },
      };
    case 'light_green':
    case 'light_yellow':
      return { key: `profiles.occupancy.${purpose.kind}`, params: { light: purpose.light } };
    default:
      return { key: `profiles.occupancy.${purpose.kind}`, params: { lane: purpose.lane } };
  }
}
