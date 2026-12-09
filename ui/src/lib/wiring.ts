// Testing a track profile's wiring: what each input and output of the
// controller is for, and what the levels the controller reports mean.

import type { InputFile, LaneFile, Level, OutputFile, TrackFile } from './profiles';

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
  refuel_points: boolean;
  chaos: boolean;
}

/** What a controller is and can do, as it says. */
export interface ControllerInfo {
  firmware: string | null;
  inputs: number | null;
  outputs: number | null;
  features: ControllerFeatures;
}

const FEATURES = [
  'lane_power',
  'halts',
  'start_lights',
  'own_start_lights',
  'sectors',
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
  | { kind: 'sensor' | 'power' | RefuelInput; lane: number }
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
