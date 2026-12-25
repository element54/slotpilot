// Testing a track profile's wiring: what each input and output of each
// device is for, and what the levels a device reports mean. Every pin
// names its device; the levels are those of one device, so pins on other
// devices are unknown (`null`) there.

import type { components } from './api-types';
import {
  fileButtons,
  type WiredButtonFile,
  type DeviceForm,
  type InputFile,
  type LampFile,
  type LaneFile,
  type Level,
  type TrackFile,
  type TrackForm,
} from './profiles';
import { validBoxNumber } from './controllerConnection';
import type { MessageKey, Params } from './i18n';
import { lampSlots } from './lamps';
import { purposeText } from './occupancy';
import { isOsrp, validUid } from './osrp';

type Schemas = components['schemas'];

/** The levels of a controller's inputs and outputs: `true` is high; input
 * or output `n` is entry `n - 1`. */
type IoLevels = Schemas['IoDto'];

/** What a controller can switch and report with its wiring. */
type ControllerFeatures = Schemas['FeaturesDto'];

/** A pin a controller offers, with the name it gives it (e.g. `DI1`). */
export type PinName = Schemas['PinNameDto'];

type Feature = keyof ControllerFeatures;

/** Every feature, in a fixed order (one the API adds and this misses fails
 * the type check). */
const FEATURES = Object.keys({
  lane_power: true,
  halts: true,
  start_lights: true,
  own_start_lights: true,
  sectors: true,
  speed_trap: true,
  refuel_points: true,
  chaos: true,
} satisfies Record<Feature, true>) as Feature[];

/** The features a controller has, in a fixed order. */
export function featureList(features: ControllerFeatures): Feature[] {
  return FEATURES.filter((feature) => features[feature]);
}

/** What a pin is for: a lane's sensor, chaos button, relay, refuel
 * sensor or refuel zone entry or exit (`lane` counting from 0), a chaos
 * button of no lane, a start button (`button` counting from 1), or a lamp of a start light (`light`: which start
 * light over all devices, `lamp`: which red or amber, both counting from
 * 1; `null` for the one red of a traffic light or a drag tree). */
export type PinUse =
  | { kind: 'sensor' | 'power' | RefuelInput | TrapInput; lane: number }
  | { kind: 'timing_point'; lane: number; point: number }
  | { kind: 'chaos'; lane: number | null }
  | { kind: 'ready'; lane: number }
  | { kind: 'start'; button: number; lane: null }
  | { kind: LightKind; light: number; lamp: number | null; lane: null };

/** A lamp of the start lights on the controller. */
export type LightKind = 'light_red' | 'light_amber' | 'light_green' | 'light_yellow';

/** A lamp of a start light: which start light over all devices and which
 * red or amber (both counting from 1; `null` for green, yellow and the one
 * red of a traffic light or a drag tree). */
interface Lamp {
  kind: LightKind;
  light: number;
  lamp: number | null;
  pin: LampFile;
}

/** The lamps of the start lights on the device `device`, in order: those
 * of each light in the order of its type's lamps (`lampSlots`), the lights
 * numbered over all devices in the file's order (the one plugged into a
 * Bepfe-Impulselektronik counts and has no outputs). */
function lamps(track: TrackFile, device: string): Lamp[] {
  let light = 0;
  return track.devices.flatMap((each) => {
    const found = (each.start_lights ?? []).flatMap((lights) => {
      light += 1;
      if (each.id !== device || lights.kind !== 'outputs') return [];
      const type = lights.type ?? 'f1';
      return lampSlots(type).flatMap((slot): Lamp[] => {
        const [kind, lamp, pin]: [LightKind, number | null, LampFile | undefined] =
          slot.color === 'red'
            ? ['light_red', type === 'f1' ? slot.index + 1 : null, lights.red?.[slot.index]]
            : slot.color === 'amber'
              ? ['light_amber', slot.index + 1, lights.ambers?.[slot.index]]
              : [`light_${slot.color}`, null, lights[slot.color]];
        return pin ? [{ kind, light, lamp, pin }] : [];
      });
    });
    if (each.connection.kind === 'bepfe' && each.connection.start_light) light += 1;
    return found;
  });
}

/** How the pages name the lamp of a start light a pin is for, as a text of
 * the catalogue, as the track profile's pins name it (`purposeText`):
 * "Start light 1: red 3", "Start light 2: red", "Start light 1: amber 2". */
export function lampUseText(use: { kind: LightKind; light: number; lamp: number | null }): {
  key: MessageKey;
  params: Params;
} {
  switch (use.kind) {
    case 'light_red':
      return purposeText({ kind: 'light_red', light: use.light, lamp: use.lamp });
    case 'light_amber':
      return purposeText({ kind: 'light_amber', light: use.light, lamp: use.lamp ?? 1 });
    default:
      return purposeText({ kind: use.kind, light: use.light });
  }
}

/** Each lamp of the start lights on `device` with its output and whether
 * it is on; `null` where the device does not report the output. */
export function lightStates(
  track: TrackFile,
  device: string,
  io: IoLevels,
): { kind: LightKind; light: number; lamp: number | null; output: number; on: boolean | null }[] {
  return lamps(track, device).map(({ kind, light, lamp, pin }) => {
    const level = io.outputs[pin.output - 1];
    return {
      kind,
      light,
      lamp,
      output: pin.output,
      on: level === undefined ? null : isActive(level, pin.on),
    };
  });
}

/** The levels each device reports, by device id; a device without
 * levels (not connected, or one that reports none) is left out. */
export type LevelsByDevice = Partial<Record<string, IoLevels>>;

/** The level of input `pin` in its device's levels, as active or not;
 * `null` for no pin, or one whose device does not report it. */
function inputActive(
  pin: { device: string; input: number; active: Level } | undefined,
  levels: LevelsByDevice,
): boolean | null {
  if (!pin) return null;
  const level = levels[pin.device]?.inputs[pin.input - 1];
  return level === undefined ? null : isActive(level, pin.active);
}

/** What an input of a refuel point is for. */
type RefuelInput = 'refuel' | 'refuel_entry' | 'refuel_exit';

/** The inputs of a lane's refuel point apart from start/finish. */
function refuelInputs(lane: LaneFile): { kind: RefuelInput; pin: InputFile }[] {
  const refuel = lane.refuel;
  const inputs: { kind: RefuelInput; pin: InputFile | undefined }[] =
    refuel?.kind === 'sensor'
      ? [{ kind: 'refuel', pin: refuel.sensor }]
      : refuel?.kind === 'zone'
        ? [
            { kind: 'refuel_entry', pin: refuel.entry },
            { kind: 'refuel_exit', pin: refuel.exit },
          ]
        : [];
  return inputs.flatMap(({ kind, pin }) => (pin ? [{ kind, pin }] : []));
}

/** What an input of a speed trap of sensors is for. */
type TrapInput = 'trap_entry' | 'trap_exit';

/** An input of a lane for timing: a timing point (`point` counting from
 * 1) or a sensor of its speed trap. */
interface TimingInput {
  kind: 'timing_point' | TrapInput;
  point: number | null;
  pin: InputFile;
}

/** The inputs of a lane's timing points and speed trap. */
function timingInputs(lane: LaneFile): TimingInput[] {
  const points = (lane.timing_points ?? []).flatMap((point, index) =>
    point.sensor ? [{ kind: 'timing_point' as const, point: index + 1, pin: point.sensor }] : [],
  );
  const trap = lane.speed_trap?.kind === 'sensors' ? lane.speed_trap : null;
  const traps = [
    { kind: 'trap_entry' as const, point: null, pin: trap?.entry },
    { kind: 'trap_exit' as const, point: null, pin: trap?.exit },
  ].flatMap(({ kind, point, pin }) => (pin ? [{ kind, point, pin }] : []));
  return [...points, ...traps];
}

/** The inputs of each lane's timing points and speed trap and whether
 * each is active (a car passing it), by the levels of its device; `null`
 * where its device does not report it. */
export function timingStates(
  track: TrackFile,
  levels: LevelsByDevice,
): {
  kind: TimingInput['kind'];
  point: number | null;
  device: string;
  input: number;
  active: boolean | null;
}[][] {
  return track.lanes.map((lane) =>
    timingInputs(lane).map(({ kind, point, pin }) => ({
      kind,
      point,
      device: pin.device,
      input: pin.input,
      active: inputActive(pin, levels),
    })),
  );
}

/** Whether a pin at `high` counts as active at the `active` level. */
export function isActive(high: boolean, active: Level): boolean {
  return high === (active === 'high');
}

/** The other lanes (counting from 0) whose power the relay of `lane`
 * switches too: those with the same output of the same device. */
export function relaySharers(track: Pick<TrackFile, 'lanes'>, lane: number): number[] {
  const relay = track.lanes[lane]?.power;
  if (!relay) return [];
  return track.lanes.flatMap((other, index) =>
    index !== lane && other.power?.device === relay.device && other.power.output === relay.output
      ? [index]
      : [],
  );
}

/** What the levels of the devices mean for each lane: car on the sensor,
 * chaos button pressed, power on; `null` where the lane has no such pin
 * or its device does not report it. */
export function laneStates(
  track: TrackFile,
  levels: LevelsByDevice,
): { sensor: boolean | null; chaos: boolean | null; power: boolean | null }[] {
  return track.lanes.map((lane, index) => {
    const power = lane.power;
    const level = power ? levels[power.device]?.outputs[power.output - 1] : undefined;
    const chaos = laneChaosButtons(track, index).map((button) => inputActive(button, levels));
    return {
      sensor: inputActive(lane.sensor, levels),
      chaos: chaos.includes(true) ? true : chaos.length > 0 && !chaos.includes(null) ? false : null,
      power: level === undefined || !power ? null : isActive(level, power.on),
    };
  });
}

/** The inputs of each lane's refuel point and whether each is active
 * (a car over the refuel sensor, or passing the zone's entry or exit), by
 * the levels of its device; `null` where its device does not report it. */
export function refuelStates(
  track: TrackFile,
  levels: LevelsByDevice,
): { kind: RefuelInput; device: string; input: number; active: boolean | null }[][] {
  return track.lanes.map((lane) =>
    refuelInputs(lane).map(({ kind, pin }) => ({
      kind,
      device: pin.device,
      input: pin.input,
      active: inputActive(pin, levels),
    })),
  );
}

/** The chaos buttons and switches of lane `lane` (counting from 0), in
 * the profile's order. */
export function laneChaosButtons(track: TrackFile, lane: number): WiredButtonFile[] {
  return fileButtons(track).filter(
    (button) => button.action === 'chaos' && button.lane === lane + 1,
  );
}

/** The ready buttons of lane `lane` (counting from 0), in the profile's
 * order. */
export function laneReadyButtons(track: TrackFile, lane: number): WiredButtonFile[] {
  return fileButtons(track).filter(
    (button) => button.action === 'ready' && button.lane === lane + 1,
  );
}

/** Whether a ready button of each lane is pressed now, read from the
 * levels of its device: `true` while any is, `null` for a lane without
 * one or whose device does not report it. */
export function laneReadyStates(track: TrackFile, levels: LevelsByDevice): (boolean | null)[] {
  return track.lanes.map((_, index) => {
    const ready = laneReadyButtons(track, index).map((button) => inputActive(button, levels));
    return ready.includes(true) ? true : ready.length > 0 && !ready.includes(null) ? false : null;
  });
}

/** The start buttons, in the profile's order. */
function startButtons(track: TrackFile): WiredButtonFile[] {
  return fileButtons(track).filter((button) => button.action === 'start');
}

/** Each start button (`button` counting the start buttons from 1) with
 * its input and whether it is pressed, read from the levels of its
 * device; `null` where its device does not report it. */
export function startButtonStates(
  track: TrackFile,
  levels: LevelsByDevice,
): { button: number; device: string; input: number; pressed: boolean | null }[] {
  return startButtons(track).map((pin, index) => ({
    button: index + 1,
    device: pin.device,
    input: pin.input,
    pressed: inputActive(pin, levels),
  }));
}

/** What each input and output of `device` is for, by number. */
export function ioLabels(
  track: TrackFile,
  device: string,
): {
  inputs: Map<number, PinUse[]>;
  outputs: Map<number, PinUse[]>;
} {
  const inputs = new Map<number, PinUse[]>();
  const outputs = new Map<number, PinUse[]>();
  const add = (map: Map<number, PinUse[]>, number: number, use: PinUse) =>
    map.set(number, [...(map.get(number) ?? []), use]);
  const input = (pin: InputFile | undefined, use: PinUse) => {
    if (pin?.device === device) add(inputs, pin.input, use);
  };
  track.lanes.forEach((lane, index) => {
    input(lane.sensor, { kind: 'sensor', lane: index });
    if (lane.power?.device === device) {
      add(outputs, lane.power.output, { kind: 'power', lane: index });
    }
    for (const { kind, pin } of refuelInputs(lane)) input(pin, { kind, lane: index });
    for (const { kind, point, pin } of timingInputs(lane)) {
      input(
        pin,
        kind === 'timing_point' ? { kind, lane: index, point: point ?? 1 } : { kind, lane: index },
      );
    }
  });
  for (const button of fileButtons(track)) {
    if (button.action === 'chaos') {
      input(button, { kind: 'chaos', lane: button.lane === undefined ? null : button.lane - 1 });
    } else if (button.action === 'ready' && button.lane !== undefined) {
      input(button, { kind: 'ready', lane: button.lane - 1 });
    }
  }
  startButtons(track).forEach((button, index) =>
    input(button, { kind: 'start', button: index + 1, lane: null }),
  );
  for (const { kind, light, lamp, pin } of lamps(track, device)) {
    add(outputs, pin.output, { kind, light, lamp, lane: null });
  }
  return { inputs, outputs };
}

/** The numbers of the inputs whose level differs between `before` and
 * `after`; none without `before`. */
export function changedInputs(before: boolean[] | null, after: boolean[]): number[] {
  if (before === null) return [];
  return after.flatMap((level, index) =>
    index < before.length && before[index] !== level ? [index + 1] : [],
  );
}

/** One input or output as shown: its number, level and name, if any. */
interface PinCell {
  number: number;
  high: boolean;
  label: string | null;
}

/** The inputs or outputs to show: every number `levels` covers, or, if
 * the controller lists its pins, only those it offers for that use, with
 * their names, if any. */
export function pinCells(levels: boolean[], pins: PinName[], use: 'input' | 'output'): PinCell[] {
  if (pins.length === 0) {
    return levels.map((high, index) => ({ number: index + 1, high, label: null }));
  }
  return pins
    .filter((pin) => pin[use])
    .map((pin) => ({
      number: pin.number,
      high: levels[pin.number - 1] ?? false,
      label: pin.label === '' ? null : pin.label,
    }));
}

/** The name the controller gives pin `number`, if any (a Cockpit-XP
 * controller's pins have none, an empty label). */
export function pinLabel(pins: PinName[], number: number): string | null {
  return pins.find((pin) => pin.number === number)?.label || null;
}

/** A pin's number with its name, if it has one: `4 (DI1)`. */
export function pinText(pins: PinName[], number: number): string {
  const label = pinLabel(pins, number);
  return label === null ? String(number) : `${number} (${label})`;
}

/** What the service is asked for the pins last seen of a device: the saved
 * track profile, the device and the serial port (`GET
 * /api/diagnostics/pins`). */
export type PinsQuery = { track?: string; device?: string; port?: string };

/** What to ask the service for the pins of a device of a track profile in
 * the editor: the device by its id if its fields name it (an OSRP
 * device's uid, the Cockpit-XP Arduino Due's port as `cockpitxp-due:<port>`, the
 * USB box's number as `cockpitxp-usb-box:<number>`), an OSRP device on a
 * serial port by that port (with the saved profile `id`, which stands in
 * while the service has seen none there), else, for the main device, the
 * device the saved profile `id` connected to last; `null` for the
 * simulator, the Raspberry Pi's pins (known without asking) or a device
 * nothing tells of yet, as in a profile not saved. */
export function pinsQuery(
  form: Pick<DeviceForm, 'id' | 'main' | 'kind' | 'tcpBy' | 'uid' | 'port' | 'boxNumber'>,
  id: string | null,
): PinsQuery | null {
  const byTrack = id === null || !form.main ? null : { track: id };
  switch (form.kind) {
    case 'simulator':
    case 'rpi_gpio':
      return null;
    case 'cockpitxp_arduino_due': {
      const port = form.port.trim();
      return port === '' ? byTrack : { device: `cockpitxp-due:${port}` };
    }
    case 'cockpitxp_usb_box': {
      const box = form.boxNumber;
      return box !== null && validBoxNumber(box) ? { device: `cockpitxp-usb-box:${box}` } : byTrack;
    }
  }
  if (!isOsrp(form.kind)) return null;
  const port = form.port.trim();
  if (form.kind === 'osrp_serial' && port !== '') {
    return id === null ? { port } : { port, track: id, device: form.id };
  }
  const uid = form.uid.trim();
  const byUid = form.kind === 'osrp_ble' || (form.kind === 'osrp_tcp' && form.tcpBy === 'uid');
  if (byUid && validUid(uid)) {
    return { device: uid };
  }
  return byTrack;
}

/** What to ask the service for the pins of each device of a track profile
 * in the editor, by device id (`pinsQuery`); devices with nothing to ask
 * are left out. */
export function pinQueries(
  form: Pick<TrackForm, 'devices'>,
  id: string | null,
): Record<string, PinsQuery> {
  return Object.fromEntries(
    form.devices.flatMap((device) => {
      const query = pinsQuery(device, id);
      return query === null ? [] : [[device.id, query]];
    }),
  );
}

/** What the editor says beside a pin number: the device's name for it,
 * or that the device has no such pin for this use (also for text that
 * names no pin, `NaN`); `null` while nothing is typed, the pins are
 * unknown or the pin has no name. */
export function pinHint(
  pins: PinName[],
  number: number | null,
  use: 'input' | 'output',
): { label: string } | { missing: true } | null {
  if (number !== null && Number.isNaN(number)) return { missing: true };
  if (number === null || pins.length === 0) return null;
  const pin = pins.find((pin) => pin.number === number && pin[use]);
  if (!pin) return { missing: true };
  return pin.label === '' ? null : { label: pin.label };
}
