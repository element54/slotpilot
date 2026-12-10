// Testing a track profile's wiring: what each input and output of the
// controller is for, and what the levels the controller reports mean.

import type { InputFile, LaneFile, Level, OutputFile, TrackFile, TrackForm } from './profiles';
import { validUid } from './osrp';

/** The levels of a controller's inputs and outputs: `true` is high; input
 * or output `n` is entry `n - 1`. */
export interface IoLevels {
  inputs: boolean[];
  outputs: boolean[];
}

/** What a controller can switch and report with its wiring; mirrors
 * `FeaturesDto` in crates/slotpilot-server/src/app.rs. */
export interface ControllerFeatures {
  lane_power: boolean;
  halts: boolean;
  start_lights: boolean;
  own_start_lights: boolean;
  sectors: boolean;
  speed_trap: boolean;
  refuel_points: boolean;
  chaos: boolean;
}

/** A pin a controller offers, with the name it gives it (e.g. `DI1`);
 * mirrors `PinNameDto` in crates/slotpilot-server/src/app.rs. */
export interface PinName {
  number: number;
  label: string;
  input: boolean;
  output: boolean;
}

/** What a controller is and can do, as it says. */
export interface ControllerInfo {
  firmware: string | null;
  inputs: number | null;
  outputs: number | null;
  features: ControllerFeatures;
  /** The device's own id, e.g. an OSRP device's uid. */
  device_id: string | null;
  /** The pins it names; empty if it names none. */
  pins: PinName[];
}

const FEATURES = [
  'lane_power',
  'halts',
  'start_lights',
  'own_start_lights',
  'sectors',
  'speed_trap',
  'refuel_points',
  'chaos',
] as const;
export type Feature = (typeof FEATURES)[number];

/** The features a controller has, in a fixed order. */
export function featureList(features: ControllerFeatures): Feature[] {
  return FEATURES.filter((feature) => features[feature]);
}

/** What a pin is for: a lane's sensor, chaos button, relay, refuel
 * sensor or refuel zone entry or exit (`lane` counting from 0), a chaos
 * button of no lane, or a lamp of the start lights (`light`: which red,
 * counting from 1). */
export type PinUse =
  | { kind: 'sensor' | 'power' | RefuelInput | TrapInput; lane: number }
  | { kind: 'timing_point'; lane: number; point: number }
  | { kind: 'chaos'; lane: number | null }
  | { kind: LightKind; light: number | null; lane: null };

/** A lamp of the start lights on the controller. */
export type LightKind = 'light_red' | 'light_green' | 'light_yellow';

/** The lamps of the track's start lights, in order: the reds, green, yellow. */
function lamps(track: TrackFile): { kind: LightKind; light: number | null; pin: OutputFile }[] {
  const lights = track.start_lights;
  if (!lights) return [];
  return [
    ...(lights.red ?? []).map((pin, index) => ({
      kind: 'light_red' as const,
      light: index + 1,
      pin,
    })),
    ...(lights.green ? [{ kind: 'light_green' as const, light: null, pin: lights.green }] : []),
    ...(lights.yellow ? [{ kind: 'light_yellow' as const, light: null, pin: lights.yellow }] : []),
  ];
}

/** Each lamp of the start lights with its output and whether it is on;
 * `null` where the controller does not report the output. */
export function lightStates(
  track: TrackFile,
  io: IoLevels,
): { kind: LightKind; light: number | null; output: number; on: boolean | null }[] {
  return lamps(track).map(({ kind, light, pin }) => {
    const level = io.outputs[pin.output - 1];
    return {
      kind,
      light,
      output: pin.output,
      on: level === undefined ? null : isActive(level, pin.on),
    };
  });
}

/** What an input of a refuel point is for. */
export type RefuelInput = 'refuel' | 'refuel_entry' | 'refuel_exit';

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
export type TrapInput = 'trap_entry' | 'trap_exit';

/** An input of a lane for timing: a timing point (`point` counting from
 * 1) or a sensor of its speed trap. */
export interface TimingInput {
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
 * each is active (a car passing it); `null` where the controller does not
 * report the input. */
export function timingStates(
  track: TrackFile,
  io: IoLevels,
): { kind: TimingInput['kind']; point: number | null; input: number; active: boolean | null }[][] {
  return track.lanes.map((lane) =>
    timingInputs(lane).map(({ kind, point, pin }) => {
      const level = io.inputs[pin.input - 1];
      return {
        kind,
        point,
        input: pin.input,
        active: level === undefined ? null : isActive(level, pin.active),
      };
    }),
  );
}

/** Whether a pin at `high` counts as active at the `active` level. */
export function isActive(high: boolean, active: Level): boolean {
  return high === (active === 'high');
}

/** What the levels mean for each lane: car on the sensor, chaos button
 * pressed, power on; `null` where the lane has no such pin or the
 * controller does not report it. */
export function laneStates(
  track: TrackFile,
  io: IoLevels,
): { sensor: boolean | null; chaos: boolean | null; power: boolean | null }[] {
  const input = (pin: { input: number; active: Level } | undefined) => {
    const level = pin ? io.inputs[pin.input - 1] : undefined;
    return level === undefined || !pin ? null : isActive(level, pin.active);
  };
  return track.lanes.map((lane) => {
    const level = lane.power ? io.outputs[lane.power.output - 1] : undefined;
    return {
      sensor: input(lane.sensor),
      chaos: input(lane.chaos_button),
      power: level === undefined || !lane.power ? null : isActive(level, lane.power.on),
    };
  });
}

/** The inputs of each lane's refuel point and whether each is active
 * (a car over the refuel sensor, or passing the zone's entry or exit);
 * `null` where the controller does not report the input. */
export function refuelStates(
  track: TrackFile,
  io: IoLevels,
): { kind: RefuelInput; input: number; active: boolean | null }[][] {
  return track.lanes.map((lane) =>
    refuelInputs(lane).map(({ kind, pin }) => {
      const level = io.inputs[pin.input - 1];
      return {
        kind,
        input: pin.input,
        active: level === undefined ? null : isActive(level, pin.active),
      };
    }),
  );
}

/** What each input and output is for, by number. */
export function ioLabels(track: TrackFile): {
  inputs: Map<number, PinUse[]>;
  outputs: Map<number, PinUse[]>;
} {
  const inputs = new Map<number, PinUse[]>();
  const outputs = new Map<number, PinUse[]>();
  const add = (map: Map<number, PinUse[]>, number: number, use: PinUse) =>
    map.set(number, [...(map.get(number) ?? []), use]);
  track.lanes.forEach((lane, index) => {
    if (lane.sensor) add(inputs, lane.sensor.input, { kind: 'sensor', lane: index });
    if (lane.chaos_button) add(inputs, lane.chaos_button.input, { kind: 'chaos', lane: index });
    if (lane.power) add(outputs, lane.power.output, { kind: 'power', lane: index });
    for (const { kind, pin } of refuelInputs(lane)) add(inputs, pin.input, { kind, lane: index });
    for (const { kind, point, pin } of timingInputs(lane)) {
      add(
        inputs,
        pin.input,
        kind === 'timing_point' ? { kind, lane: index, point: point ?? 1 } : { kind, lane: index },
      );
    }
  });
  for (const button of track.chaos_buttons ?? []) {
    add(inputs, button.input, { kind: 'chaos', lane: null });
  }
  for (const { kind, light, pin } of lamps(track)) {
    add(outputs, pin.output, { kind, light, lane: null });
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
export interface PinCell {
  number: number;
  high: boolean;
  label: string | null;
}

/** The inputs or outputs to show: every number `levels` covers, or, if
 * the controller names its pins, only those it offers for that use, with
 * their names. */
export function pinCells(levels: boolean[], pins: PinName[], use: 'input' | 'output'): PinCell[] {
  if (pins.length === 0) {
    return levels.map((high, index) => ({ number: index + 1, high, label: null }));
  }
  return pins
    .filter((pin) => pin[use])
    .map((pin) => ({
      number: pin.number,
      high: levels[pin.number - 1] ?? false,
      label: pin.label,
    }));
}

/** The name the controller gives pin `number`, if any. */
export function pinLabel(pins: PinName[], number: number): string | null {
  return pins.find((pin) => pin.number === number)?.label ?? null;
}

/** A pin's number with its name, if it has one: `4 (DI1)`. */
export function pinText(pins: PinName[], number: number): string {
  const label = pinLabel(pins, number);
  return label === null ? String(number) : `${number} (${label})`;
}

/** What to ask the service for the pins of the device a track profile in
 * the editor uses: the device by its uid if the profile names one, else
 * the device the saved profile `id` connected to last; `null` for
 * controllers that name no pins or a profile not saved yet. */
export function pinsQuery(
  form: Pick<TrackForm, 'controller' | 'tcpBy' | 'uid'>,
  id: string | null,
): { track: string } | { device: string } | null {
  if (form.controller !== 'osrp_serial' && form.controller !== 'osrp_tcp') return null;
  const uid = form.uid.trim();
  if (form.controller === 'osrp_tcp' && form.tcpBy === 'uid' && validUid(uid)) {
    return { device: uid };
  }
  return id === null ? null : { track: id };
}

/** What the editor says beside a pin number: the device's name for it,
 * or that the device has no such pin for this use; `null` while nothing
 * is typed or the pins are unknown. */
export function pinHint(
  pins: PinName[],
  number: number | null,
  use: 'input' | 'output',
): { label: string } | { missing: true } | null {
  if (number === null || pins.length === 0) return null;
  const pin = pins.find((pin) => pin.number === number && pin[use]);
  return pin ? { label: pin.label } : { missing: true };
}
