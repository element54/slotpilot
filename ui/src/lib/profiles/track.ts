// Track profiles: their files and the form that edits them, with lanes,
// the buttons at the track and wiring. Devices and start lights are in
// `devices.ts`.

import { isCarreraCu } from '../controllerConnection';
import { limitParams, limits } from '../limits';
import { TextList } from '../i18n';
import { purposeText, trackPins, type PinPurpose } from '../occupancy';
import { isOsrp } from '../osrp';
import { RPI_GPIO_FIRST, RPI_GPIO_LAST, gpioJobs, isGpioPin } from '../rpiGpio';
import type { PinName } from '../wiring';
import {
  buttonDevice,
  defaultDevice,
  deviceFile,
  deviceForm,
  deviceProblems,
  hasLevels,
  lightProblems,
  mainDevice,
  newDeviceForm,
  pinLimits,
  takesButtons,
  trackLights,
  type DeviceForm,
  type LampForm,
  type Level,
} from './devices';
import {
  positiveSeconds,
  roundSeconds,
  type NumberField,
  type Problem,
  type Schemas,
} from './shared';

export const MAX_LANES = limits.lanes;
/** The most lanes a track whose main device is the simulator can have, as
 * many as it offers. */
export const SIMULATOR_LANES = limits.simulator_lanes;

/** The most lanes and timing points a Carrera Control Unit as the main
 * device has: its cars 1 to 6, and its check lanes. */
export const CARRERA_CU_LANES = limits.carrera_cu_lanes;
export const CARRERA_CU_TIMING_POINTS = limits.carrera_cu_timing_points;

export type Grid = TrackFile['grid'];

/** A controller input and the level at which it counts as active. */
export type InputFile = Schemas['TrackProfileInput'];

/** A button or switch at the track: its input, whether it is a button
 * or a switch (`kind` missing: a button; only chaos may be a switch), what
 * it does (`action`) and, for chaos and ready, the lane it belongs to
 * (counting from 1; missing: of no lane, which a ready button never is). */
export type ButtonFile = Schemas['TrackProfileButton'];

/** What a button at the track does: pause (`chaos`), start, or say a
 * lane's driver is ready to start (`ready`). */
export type ButtonAction = ButtonFile['action'];

/** The actions of buttons, in the order the form offers them. */
export const BUTTON_ACTIONS: readonly ButtonAction[] = ['chaos', 'start', 'ready'];

/** What the start key of a Control Unit may do: chaos or start, never
 * ready, as it is no lane's. */
export type KeyAction = Exclude<ButtonAction, 'ready'>;

/** The actions of the start key, in the order the form offers them. */
export const KEY_ACTIONS: readonly KeyAction[] = ['chaos', 'start'];

/** A chaos input as files before `buttons` had it (a lane's
 * `chaos_button`, `chaos_buttons`); still read. */
type ChaosInputFile = Schemas['TrackProfileChaosInput'];

/** A controller output and the level that switches its load on. */
export type OutputFile = Schemas['TrackProfileOutput'];

export type LaneFile = Schemas['TrackProfileLane'];

/** A speed trap: two sensors of its own `distance_cm` apart (needed by the
 * Cockpit-XP controller), or one of the lane's sectors, `length_cm` long. */
type SpeedTrapFile = Schemas['TrackProfileSpeedTrap'];

/** The most timing points a lane may have, as the service allows. */
export const MAX_TIMING_POINTS = limits.timing_points;

/** Where a lane's car refuels: over the start/finish sensor, over a refuel
 * sensor of its own, in a refuel zone between an entry and an exit sensor,
 * or nowhere. The inputs are needed by the Cockpit-XP controller. */
type LaneRefuelFile = Schemas['TrackProfileRefuel'];

type RefuelKind = LaneRefuelFile['kind'];

/** The kinds of refuel point, in the order the form offers them. */
export const REFUEL_KINDS: readonly RefuelKind[] = ['start_finish', 'sensor', 'zone', 'none'];

export type TrackFile = Schemas['TrackProfile'];

/** An input or output as the form edits it: a lamp's fields and the id
 * of the device it is on (kept while nothing is wired). */
export interface PinForm extends LampForm {
  device: string;
}

/** A button at the track as the form edits it: a pin, whether it is a
 * switch rather than a button, what it does and its lane (counting from
 * 1; `null`: of no lane). A start button is a button of no lane: its
 * `switch` and `lane` are kept for switching back to chaos but not
 * written. A ready button is a button of a lane: its `switch` is kept but
 * not written. */
export interface ButtonForm extends PinForm {
  switch: boolean;
  action: ButtonAction;
  lane: number | null;
}

export interface LaneForm {
  /** Empty: the lane is shown by its number. */
  name: string;
  color: string;
  minLapS: NumberField;
  /** Whole centimetres; empty: unknown. */
  lengthCm: NumberField;
  sensor: PinForm;
  power: PinForm;
  refuel: RefuelKind;
  /** The inputs of each kind of refuel point; those of kinds not chosen
   * are kept for switching back. */
  refuelSensor: PinForm;
  refuelEntry: PinForm;
  refuelExit: PinForm;
  /** The timing points in the direction of travel; empty ones are left
   * out of the file. */
  timingPoints: PinForm[];
  /** How the top speed is measured. The fields of the kind not chosen
   * are kept for switching back. */
  trap: SpeedTrapKind;
  trapEntry: PinForm;
  trapExit: PinForm;
  /** Whole centimetres between the trap's sensors. */
  trapDistanceCm: NumberField;
  /** The sector timed, counting from 1, and its length in whole
   * centimetres. */
  trapSector: NumberField;
  trapLengthCm: NumberField;
}

/** How a lane's top speed is measured, if at all. */
type SpeedTrapKind = 'none' | SpeedTrapFile['kind'];

/** The kinds of speed trap, in the order the form offers them. */
export const SPEED_TRAP_KINDS: readonly SpeedTrapKind[] = ['none', 'sensors', 'sector'];

export interface TrackForm {
  name: string;
  grid: Grid;
  lanes: LaneForm[];
  /** The devices the track is wired to, in the file's order. */
  devices: DeviceForm[];
  /** The buttons at the track, chaos, start and ready, in the file's order;
   * those not wired are left out. */
  buttons: ButtonForm[];
  /** What the start key of a Control Unit as the main device does:
   * chaos (the default) or start; written as the first of the buttons. */
  startKey: KeyAction;
  /** How long a start button is held before it fires, in seconds. */
  startHoldS: NumberField;
  /** When a lane's sensor counts as bouncing: more than
   * `bounceRejections` passes rejected as too soon within `bounceLaps`
   * laps. */
  bounceRejections: NumberField;
  bounceLaps: NumberField;
  /** How many marks a lap has, for the metre lap; `null`: not known. */
  marksPerLap: NumberField;
}

/** The rule for bouncing sensors when a track profile names none. */
const BOUNCE_REJECTIONS = 2;
const BOUNCE_LAPS = 5;
/** The most rejections and laps of that rule. */
export const MAX_BOUNCE = limits.sensor_bounce;

/** The most marks a lap may have. */
export const MAX_MARKS_PER_LAP = limits.marks_per_lap;

/** How long a start button is held before it fires unless the profile
 * says otherwise, and the shortest and longest hold it may set, in
 * seconds. */
export const START_HOLD_DEFAULT_S = limits.start_button_hold_s_default;
export const START_HOLD_MIN_S = limits.start_button_hold_s_min;
export const START_HOLD_MAX_S = limits.start_button_hold_s_max;

/** The pins of a device of the track, as last seen when it was connected
 * (`seen`: when, as shown). */
export interface SeenPins {
  pins: PinName[];
  seen: string;
}

/** The pins last seen of the track's devices, by device id; a device
 * missing is one whose pins are unknown. */
export type SeenDevicePins = Readonly<Partial<Record<string, SeenPins>>>;

/** Lane colours offered for new lanes, one per lane. */
const laneColors: readonly string[] = [
  '#3b82f6',
  '#ef4444',
  '#22c55e',
  '#eab308',
  '#a855f7',
  '#f97316',
  '#06b6d4',
  '#ec4899',
  '#84cc16',
  '#14b8a6',
  '#1e3a8a',
  '#92400e',
  '#64748b',
  '#7f1d1d',
  '#166534',
  '#5b21b6',
];

const DEFAULT_MIN_LAP_S = 1.5;

/** Nothing wired on `device`; sensors and buttons usually pull their
 * input low. */
const unwired = (device: string): PinForm => ({ device, number: null, level: 'low' });

/** A chaos button of no lane, not yet wired. */
const newButton = (device: string): ButtonForm => ({
  ...unwired(device),
  switch: false,
  action: 'chaos',
  lane: null,
});

const buttonForm = (button: WiredButtonFile): ButtonForm => ({
  device: button.device,
  number: button.input,
  level: button.active,
  switch: button.kind === 'switch',
  action: button.action,
  lane: button.lane ?? null,
});

/** A button's entry in the file; none while it is not wired. A start
 * button is written as a button of no lane, a ready button as a button. */
function buttonFile(form: ButtonForm): ButtonFile | undefined {
  const input = inputFile(form);
  if (!input) return undefined;
  const chaos = form.action === 'chaos';
  const laned = chaos || form.action === 'ready';
  return {
    ...input,
    ...(chaos && form.switch ? { kind: 'switch' as const } : {}),
    action: form.action,
    ...(laned && form.lane !== null ? { lane: form.lane } : {}),
  };
}

/** An entry of `buttons` wired to an input, not a key of a device itself
 * (a Control Unit's start key). */
export type WiredButtonFile = ButtonFile & { input: number; active: Level };

/** The buttons wired to inputs of a track profile file as the service
 * reads them: its `buttons` but the keys of devices themselves, or, in a
 * file from before them, the lanes' chaos buttons in lane order, then
 * `chaos_buttons` and `start_buttons`. */
export function fileButtons(
  file: Pick<TrackFile, 'lanes' | 'buttons' | 'chaos_buttons' | 'start_buttons'>,
): WiredButtonFile[] {
  if (file.buttons) {
    return file.buttons.filter(
      (button): button is WiredButtonFile =>
        button.key === undefined && button.input !== undefined && button.active !== undefined,
    );
  }
  const chaos = (input: ChaosInputFile, lane?: number): WiredButtonFile => ({
    ...input,
    action: 'chaos',
    ...(lane === undefined ? {} : { lane }),
  });
  return [
    ...file.lanes.flatMap((lane, index) =>
      lane.chaos_button ? [chaos(lane.chaos_button, index + 1)] : [],
    ),
    ...(file.chaos_buttons ?? []).map((input) => chaos(input)),
    ...(file.start_buttons ?? []).map((pin): WiredButtonFile => ({ ...pin, action: 'start' })),
  ];
}

/** What the start key does as the file says: chaos unless start. */
const keyAction = (action: ButtonAction | undefined): KeyAction =>
  action === 'start' ? 'start' : 'chaos';

/** A pin read from the file; one not wired is on `device`. */
const inputForm = (device: string, pin?: InputFile): PinForm =>
  pin ? { device: pin.device, number: pin.input, level: pin.active } : unwired(device);

const outputForm = (device: string, pin?: OutputFile): PinForm =>
  pin ? { device: pin.device, number: pin.output, level: pin.on } : unwired(device);

/** Whether the main device is real hardware with pins (not the
 * simulator, not a Control Unit), which needs every lane's sensor and the
 * inputs of what the lanes use. */
function realMain(form: TrackForm): boolean {
  const main = mainDevice(form);
  return main !== undefined && main.kind !== 'simulator' && !isCarreraCu(main.kind);
}

/** Whether the main device is a Carrera Control Unit, which times the
 * lanes itself (at most six, without pins, up to two timing points of its
 * check lanes), runs its own start lights and has its start key among the
 * buttons. */
export function onControlUnit(form: Pick<TrackForm, 'devices'>): boolean {
  const main = mainDevice(form);
  return main !== undefined && isCarreraCu(main.kind);
}

/** The most lanes the form adds with the track's main device: a Control
 * Unit's cars; any other main device's limit is told as a problem. */
export function maxLanes(form: Pick<TrackForm, 'devices'>): number {
  return onControlUnit(form) ? CARRERA_CU_LANES : MAX_LANES;
}

/** The most timing points a lane may have with the track's main device. */
export function maxTimingPoints(form: Pick<TrackForm, 'devices'>): number {
  return onControlUnit(form) ? CARRERA_CU_TIMING_POINTS : MAX_TIMING_POINTS;
}

/** Where a lane may refuel with the track's devices: not at a sensor or
 * zone of its own beside a Control Unit, and not at a sensor of its own
 * where only Bepfe-Impulselektroniks have inputs, which cannot tell how
 * long a car stands; there `chosen`, what the lane has, stays. */
export function refuelKinds(
  form: Pick<TrackForm, 'devices'>,
  chosen?: RefuelKind,
): readonly RefuelKind[] {
  if (onControlUnit(form)) {
    return REFUEL_KINDS.filter((kind) => kind === 'start_finish' || kind === 'none');
  }
  const sensor = form.devices.some(({ kind }) => kind === 'simulator' || takesButtons(kind));
  return REFUEL_KINDS.filter((kind) => kind !== 'sensor' || sensor || chosen === 'sensor');
}

/** Whether the level at which a pin is active or on matters: not on a
 * device whose pins have none. */
export function pinHasLevel(
  form: Pick<TrackForm, 'devices'>,
  pin: Pick<PinForm, 'device'>,
): boolean {
  const device = form.devices.find((each) => each.id === pin.device);
  return device === undefined || hasLevels(device.kind);
}

/** How a lane's top speed may be measured with the track's main device:
 * not with sensors of its own beside a Control Unit. */
export function speedTrapKinds(form: Pick<TrackForm, 'devices'>): readonly SpeedTrapKind[] {
  return onControlUnit(form)
    ? SPEED_TRAP_KINDS.filter((kind) => kind !== 'sensors')
    : SPEED_TRAP_KINDS;
}

/** A new lane, its pins on `device`, its refuel sensor on `refuel`. */
function newLane(index: number, device: string, refuel = device): LaneForm {
  return {
    name: '',
    color: laneColors[index % laneColors.length],
    minLapS: DEFAULT_MIN_LAP_S,
    lengthCm: null,
    sensor: unwired(device),
    power: unwired(device),
    refuel: 'start_finish',
    refuelSensor: unwired(refuel),
    refuelEntry: unwired(device),
    refuelExit: unwired(device),
    timingPoints: [],
    trap: 'none',
    trapEntry: unwired(device),
    trapExit: unwired(device),
    trapDistanceCm: null,
    trapSector: 1,
    trapLengthCm: null,
  };
}

/** A new track: two lanes and the simulator as its only, main device. */
export function newTrackForm(): TrackForm {
  const simulator = { ...newDeviceForm('simulator', 'Simulator', 'simulator'), main: true };
  return {
    name: '',
    grid: 'past_line',
    lanes: [newLane(0, simulator.id), newLane(1, simulator.id)],
    devices: [simulator],
    buttons: [],
    startKey: 'chaos',
    startHoldS: START_HOLD_DEFAULT_S,
    bounceRejections: BOUNCE_REJECTIONS,
    bounceLaps: BOUNCE_LAPS,
    marksPerLap: null,
  };
}

export function trackFormFrom(file: TrackFile): TrackForm {
  const devices = file.devices.map(deviceForm);
  const device = defaultDevice({ devices });
  return {
    name: file.name,
    grid: file.grid,
    lanes: file.lanes.map((lane) => ({
      name: lane.name ?? '',
      color: lane.color,
      minLapS: lane.min_lap_s,
      lengthCm: lane.length_cm ?? null,
      sensor: inputForm(device, lane.sensor),
      power: outputForm(device, lane.power),
      refuel: lane.refuel?.kind ?? 'start_finish',
      refuelSensor: inputForm(
        buttonDevice({ devices }),
        lane.refuel?.kind === 'sensor' ? lane.refuel.sensor : undefined,
      ),
      refuelEntry: inputForm(device, lane.refuel?.kind === 'zone' ? lane.refuel.entry : undefined),
      refuelExit: inputForm(device, lane.refuel?.kind === 'zone' ? lane.refuel.exit : undefined),
      ...timingForm(device, lane),
    })),
    devices,
    buttons: fileButtons(file).map(buttonForm),
    startKey: keyAction((file.buttons ?? []).find((button) => button.key === 'start')?.action),
    startHoldS: file.start_button_hold_s ?? START_HOLD_DEFAULT_S,
    bounceRejections: file.sensor_bounce?.rejections ?? BOUNCE_REJECTIONS,
    bounceLaps: file.sensor_bounce?.laps ?? BOUNCE_LAPS,
    marksPerLap: file.marks_per_lap ?? null,
  };
}

/** The timing fields of a lane's form. */
function timingForm(
  device: string,
  lane: LaneFile,
): Pick<
  LaneForm,
  | 'timingPoints'
  | 'trap'
  | 'trapEntry'
  | 'trapExit'
  | 'trapDistanceCm'
  | 'trapSector'
  | 'trapLengthCm'
> {
  const trap = lane.speed_trap;
  const sensors = trap?.kind === 'sensors' ? trap : undefined;
  const sector = trap?.kind === 'sector' ? trap : undefined;
  return {
    timingPoints: (lane.timing_points ?? []).map((point) => inputForm(device, point.sensor)),
    trap: trap?.kind ?? 'none',
    trapEntry: inputForm(device, sensors?.entry),
    trapExit: inputForm(device, sensors?.exit),
    trapDistanceCm: sensors?.distance_cm ?? null,
    trapSector: sector?.sector ?? 1,
    trapLengthCm: sector?.length_cm ?? null,
  };
}

const inputFile = (pin: PinForm): InputFile | undefined =>
  pin.number === null ? undefined : { device: pin.device, input: pin.number, active: pin.level };

const outputFile = (pin: PinForm): OutputFile | undefined =>
  pin.number === null ? undefined : { device: pin.device, output: pin.number, on: pin.level };

/** The file for a form without problems. */
export function trackFileFrom(form: TrackForm): TrackFile {
  // A simulator and a Control Unit keep timing points without inputs; a
  // Control Unit's lanes have no pins at all.
  const controlUnit = onControlUnit(form);
  const simulator = mainDevice(form)?.kind === 'simulator' || controlUnit;
  return {
    format: 'slotpilot.track',
    version: 2,
    name: form.name.trim(),
    grid: form.grid,
    devices: form.devices.map(deviceFile),
    lanes: form.lanes.map((lane) => {
      const name = lane.name.trim();
      const sensor = controlUnit ? undefined : inputFile(lane.sensor);
      const power = controlUnit ? undefined : outputFile(lane.power);
      return {
        ...(name ? { name } : {}),
        color: lane.color.toLowerCase(),
        min_lap_s: roundSeconds(lane.minLapS ?? 0),
        ...(lane.lengthCm === null ? {} : { length_cm: lane.lengthCm }),
        ...(sensor ? { sensor } : {}),
        ...(power ? { power } : {}),
        ...refuelFile(lane),
        ...timingFile(controlUnit ? withoutTimingPins(lane) : lane, simulator),
      };
    }),
    ...buttonsFile(form),
    ...(form.bounceRejections === BOUNCE_REJECTIONS && form.bounceLaps === BOUNCE_LAPS
      ? {}
      : {
          sensor_bounce: {
            rejections: form.bounceRejections ?? BOUNCE_REJECTIONS,
            laps: form.bounceLaps ?? BOUNCE_LAPS,
          },
        }),
    ...(form.marksPerLap === null ? {} : { marks_per_lap: form.marksPerLap }),
  };
}

/** A lane's refuel section: none for start/finish, the default. */
function refuelFile(lane: LaneForm): Pick<LaneFile, 'refuel'> {
  const pins = (named: Record<string, PinForm>) =>
    Object.fromEntries(
      Object.entries(named).flatMap(([name, pin]) => {
        const file = inputFile(pin);
        return file ? [[name, file]] : [];
      }),
    );
  switch (lane.refuel) {
    case 'start_finish':
      return {};
    case 'none':
      return { refuel: { kind: 'none' } };
    case 'sensor':
      return { refuel: { kind: 'sensor', ...pins({ sensor: lane.refuelSensor }) } };
    case 'zone':
      return {
        refuel: { kind: 'zone', ...pins({ entry: lane.refuelEntry, exit: lane.refuelExit }) },
      };
  }
}

/** A lane's timing points and speed trap; none without them. With the
 * simulator as the main device, timing points without an input are kept,
 * as it needs none. */
function timingFile(
  lane: LaneForm,
  simulator: boolean,
): Pick<LaneFile, 'timing_points' | 'speed_trap'> {
  const points = lane.timingPoints.flatMap((pin) => {
    const sensor = inputFile(pin);
    return sensor ? [{ sensor }] : simulator ? [{}] : [];
  });
  const entry = inputFile(lane.trapEntry);
  const exit = inputFile(lane.trapExit);
  const trap: SpeedTrapFile | undefined =
    lane.trap === 'sensors'
      ? {
          kind: 'sensors',
          ...(entry ? { entry } : {}),
          ...(exit ? { exit } : {}),
          distance_cm: lane.trapDistanceCm ?? 0,
        }
      : lane.trap === 'sector'
        ? { kind: 'sector', sector: lane.trapSector ?? 1, length_cm: lane.trapLengthCm ?? 0 }
        : undefined;
  return {
    ...(points.length > 0 ? { timing_points: points } : {}),
    ...(trap ? { speed_trap: trap } : {}),
  };
}

/** A lane with its timing points not wired, as a Control Unit's check
 * lanes have them. */
function withoutTimingPins(lane: LaneForm): LaneForm {
  return { ...lane, timingPoints: lane.timingPoints.map((pin) => ({ ...pin, number: null })) };
}

/** The inputs of a lane's timing points and of its speed trap of sensors. */
function timingPins(lane: LaneForm): PinForm[] {
  return [
    ...lane.timingPoints,
    ...(lane.trap === 'sensors' ? [lane.trapEntry, lane.trapExit] : []),
  ];
}

/** Adds a timing point after the last of the lane at `index`, not yet
 * wired; at most `MAX_TIMING_POINTS`. */
export function addTimingPoint(form: TrackForm, index: number): TrackForm {
  return {
    ...form,
    lanes: form.lanes.map((lane, i) =>
      i !== index || lane.timingPoints.length >= maxTimingPoints(form)
        ? lane
        : { ...lane, timingPoints: [...lane.timingPoints, unwired(defaultDevice(form))] },
    ),
  };
}

/** Removes timing point `point` (from 0) of the lane at `index`. */
export function removeTimingPoint(form: TrackForm, index: number, point: number): TrackForm {
  return {
    ...form,
    lanes: form.lanes.map((lane, i) =>
      i !== index
        ? lane
        : { ...lane, timingPoints: lane.timingPoints.filter((_, p) => p !== point) },
    ),
  };
}

/** The inputs of a lane's refuel point of the chosen kind. */
function refuelPins(lane: LaneForm): PinForm[] {
  switch (lane.refuel) {
    case 'sensor':
      return [lane.refuelSensor];
    case 'zone':
      return [lane.refuelEntry, lane.refuelExit];
    default:
      return [];
  }
}

/** The buttons wired and the hold time of start buttons; neither while
 * they are none and the default. A Control Unit as the main device has its
 * start key first. */
function buttonsFile(form: TrackForm): Pick<TrackFile, 'buttons' | 'start_button_hold_s'> {
  const main = mainDevice(form);
  const key: ButtonFile[] =
    main && isCarreraCu(main.kind)
      ? [{ device: main.id, key: 'start', action: form.startKey }]
      : [];
  const wired = [...key, ...form.buttons.map(buttonFile).filter((button) => button !== undefined)];
  const hold = roundSeconds(form.startHoldS ?? START_HOLD_DEFAULT_S);
  return {
    ...(wired.length > 0 ? { buttons: wired } : {}),
    ...(hold === START_HOLD_DEFAULT_S ? {} : { start_button_hold_s: hold }),
  };
}

/** Adds a button after the others: a chaos button of no lane, not yet
 * wired. */
export function addButton(form: TrackForm): TrackForm {
  return { ...form, buttons: [...form.buttons, newButton(buttonDevice(form))] };
}

export function removeButton(form: TrackForm, index: number): TrackForm {
  return { ...form, buttons: form.buttons.filter((_, i) => i !== index) };
}

/** Adds a lane after the last, in a colour no lane has yet; at most
 * `MAX_LANES`. */
export function addLane(form: TrackForm): TrackForm {
  if (form.lanes.length >= maxLanes(form)) return form;
  const used = new Set(form.lanes.map((lane) => lane.color.toLowerCase()));
  const color = laneColors.find((c) => !used.has(c)) ?? laneColors[0];
  const last = form.lanes[form.lanes.length - 1];
  const lane = {
    ...newLane(form.lanes.length, defaultDevice(form), buttonDevice(form)),
    color,
    minLapS: last?.minLapS ?? DEFAULT_MIN_LAP_S,
    lengthCm: last?.lengthCm ?? null,
  };
  return { ...form, lanes: [...form.lanes, lane] };
}

/** Removes the lane at `index`; at least one stays. Its chaos and ready
 * buttons go with it, and those of the lanes after it keep their lane. */
export function removeLane(form: TrackForm, index: number): TrackForm {
  if (form.lanes.length <= 1) return form;
  const number = index + 1;
  return {
    ...form,
    lanes: form.lanes.filter((_, i) => i !== index),
    buttons: form.buttons
      .filter((button) => button.action === 'start' || button.lane !== number)
      .map((button) =>
        button.lane !== null && button.lane > number
          ? { ...button, lane: button.lane - 1 }
          : button,
      ),
  };
}

/** What is wrong with a track form; with the pins last seen of its
 * devices (`seen`, by device id), also warnings of pins a device lacked
 * when it was last connected (it may have changed since, so they do not
 * keep the profile from being saved). */
/** Whether `value` is a whole number from `min` to `max`. */
function wholeIn(value: NumberField, min: number, max: number): boolean {
  return value !== null && Number.isInteger(value) && value >= min && value <= max;
}

export function trackProblems(form: TrackForm, seen: SeenDevicePins = {}): Problem[] {
  const problems: Problem[] = [];
  if (!form.name.trim()) problems.push({ key: 'profiles.problem.name' });
  if (form.lanes.length < 1 || form.lanes.length > MAX_LANES) {
    problems.push({ key: 'profiles.problem.lane_count', params: { max: MAX_LANES } });
  } else if (mainDevice(form)?.kind === 'simulator' && form.lanes.length > SIMULATOR_LANES) {
    problems.push({ key: 'profiles.problem.simulator_lanes', params: { max: SIMULATOR_LANES } });
  } else if (onControlUnit(form) && form.lanes.length > CARRERA_CU_LANES) {
    problems.push({ key: 'profiles.problem.carrera_cu_lanes', params: limitParams });
  }
  if (onControlUnit(form)) {
    form.lanes.forEach((lane, index) => {
      const params = { ...limitParams, number: index + 1 };
      if (lane.timingPoints.length > CARRERA_CU_TIMING_POINTS) {
        problems.push({ key: 'profiles.problem.carrera_cu_timing_points', params });
      }
      if (!refuelKinds(form).includes(lane.refuel) || lane.trap === 'sensors') {
        problems.push({ key: 'profiles.problem.carrera_cu_sensors', params });
      }
    });
  }
  form.lanes.forEach((lane, index) => {
    const number = index + 1;
    if (!/^#[0-9a-f]{6}$/i.test(lane.color)) {
      problems.push({ key: 'profiles.problem.color', params: { number } });
    }
    if (!positiveSeconds(lane.minLapS)) {
      problems.push({ key: 'profiles.problem.min_lap', params: { number } });
    }
    if (lane.lengthCm !== null && !(Number.isInteger(lane.lengthCm) && lane.lengthCm >= 1)) {
      problems.push({ key: 'profiles.problem.length', params: { number } });
    }
  });
  if (!wholeIn(form.bounceRejections, 0, MAX_BOUNCE)) {
    problems.push({ key: 'profiles.problem.bounce_rejections', params: { max: MAX_BOUNCE } });
  }
  if (!wholeIn(form.bounceLaps, 1, MAX_BOUNCE)) {
    problems.push({ key: 'profiles.problem.bounce_laps', params: { max: MAX_BOUNCE } });
  }
  if (form.marksPerLap !== null && !wholeIn(form.marksPerLap, 1, MAX_MARKS_PER_LAP)) {
    problems.push({
      key: 'profiles.problem.marks_per_lap',
      params: { max: limitParams.marks_per_lap },
    });
  }
  form.buttons.forEach((button, index) => {
    const lane = button.lane;
    if (button.action === 'ready' && (lane === null || lane < 1 || lane > form.lanes.length)) {
      problems.push({ key: 'profiles.problem.ready_lane', params: { number: index + 1 } });
    }
  });
  const hold = form.startHoldS;
  if (hold === null || !(hold >= START_HOLD_MIN_S && hold <= START_HOLD_MAX_S)) {
    problems.push({ key: 'profiles.problem.start_hold', params: limitParams });
  }
  problems.push(...deviceProblems(form));
  problems.push(...lightProblems(form));
  problems.push(...wiringProblems(form, seen));
  problems.push(...roleProblems(form));
  return problems;
}

/** What each device may carry: a device switching lane power must pause
 * the run when it fails, and a speed trap's two sensors and a refuel
 * zone's entry and exit are on one device, which times both. Warnings:
 * inputs that time laps (start/finish and refuel sensors, timing points,
 * speed traps) on a Cockpit-XP USB-Box other than the main device, whose clock
 * is matched to the main device's only roughly, or on such a
 * Bepfe-Impulselektronik, whose clock is not matched at all; lanes that
 * refuel at start/finish on a Bepfe-Impulselektronik, which reports passes
 * and not how long a car stands; input 12 of a Cockpit-XP
 * USB-Box used for anything but chaos, as one variant (the relay card
 * with 12 inputs and 4 relays) switches all its relays off while that
 * input is low, and the profile does not know the variant; chaos inputs
 * on a device that only warns; and lanes whose chaos input and power are
 * on different devices (a link in hardware from one to the other only
 * works within one device). */
function roleProblems(form: TrackForm): Problem[] {
  const problems: Problem[] = [];
  const main = mainDevice(form);
  const devices = new Map(form.devices.map((device) => [device.id, device]));
  const timed = new Set<string>();
  const relays = new Set<string>();
  /** The lanes that refuel at start/finish, by the device of that sensor. */
  const refuelling = new Map<string, number[]>();
  const chaos = new Set<string>();
  const cutting = new Set<string>();
  for (const pin of trackPins(form)) {
    if (pin.number === null || Number.isNaN(pin.number) || !devices.has(pin.device)) continue;
    const forChaos = pin.purpose.kind === 'button' && pin.purpose.action === 'chaos';
    if (pin.use === 'input' && pin.number === USB_BOX_CHAOS_INPUT && !forChaos) {
      cutting.add(pin.device);
    }
    if (TIMING_PURPOSES.has(pin.purpose.kind)) {
      if (main && pin.device !== main.id) timed.add(pin.device);
      if (
        pin.purpose.kind === 'sensor' &&
        form.lanes[pin.purpose.lane - 1].refuel === 'start_finish'
      ) {
        refuelling.set(pin.device, [...(refuelling.get(pin.device) ?? []), pin.purpose.lane]);
      }
    } else if (pin.purpose.kind === 'power') {
      relays.add(pin.device);
    } else if (forChaos) {
      chaos.add(pin.device);
    }
  }
  const lanes = form.lanes
    .map((lane, index) => ({ lane, number: index + 1 }))
    .filter(({ lane, number }) =>
      form.buttons.some(
        (button) =>
          button.action === 'chaos' &&
          button.lane === number &&
          button.number !== null &&
          lane.power.number !== null &&
          button.device !== lane.power.device &&
          devices.has(button.device) &&
          devices.has(lane.power.device),
      ),
    )
    .map(({ number }) => number);
  const wired = (pin: PinForm) =>
    pin.number !== null && !Number.isNaN(pin.number) && devices.has(pin.device);
  const split = (entry: PinForm, exit: PinForm) =>
    wired(entry) && wired(exit) && entry.device !== exit.device;
  form.lanes.forEach((lane, index) => {
    const params = { lane: index + 1 };
    if (lane.refuel === 'zone' && split(lane.refuelEntry, lane.refuelExit)) {
      problems.push({ key: 'profiles.devices.problem.zone_split', params });
    }
    if (lane.trap === 'sensors' && split(lane.trapEntry, lane.trapExit)) {
      problems.push({ key: 'profiles.devices.problem.trap_split', params });
    }
  });
  const warnings: Problem[] = [];
  for (const device of form.devices) {
    const params = { device: device.name.trim() || device.id };
    if (timed.has(device.id) && device.kind === 'cockpitxp_usb_box') {
      warnings.push({ key: 'profiles.devices.warning.usb_box_timing', params, warning: true });
    }
    if (timed.has(device.id) && device.kind === 'bepfe') {
      warnings.push({ key: 'profiles.devices.warning.bepfe_timing', params, warning: true });
    }
    const refuel = refuelling.get(device.id);
    if (refuel && device.kind === 'bepfe') {
      warnings.push({
        key: 'profiles.devices.warning.bepfe_refuel',
        params: { ...params, lanes: refuel.join(', '), count: refuel.length },
        warning: true,
      });
    }
    if (cutting.has(device.id) && device.kind === 'cockpitxp_usb_box') {
      warnings.push({ key: 'profiles.devices.warning.usb_box_input_12', params, warning: true });
    }
    if (device.main || device.onFailure !== 'warn') continue;
    if (relays.has(device.id)) {
      problems.push({ key: 'profiles.devices.problem.relay_warn', params });
    }
    if (chaos.has(device.id)) {
      warnings.push({ key: 'profiles.devices.warning.chaos_warn', params, warning: true });
    }
  }
  if (lanes.length > 0) {
    warnings.push({
      key: 'profiles.devices.warning.chaos_relay',
      params: { lanes: lanes.join(', '), count: lanes.length },
      warning: true,
    });
  }
  return [...problems, ...warnings];
}

/** The input with which the Cockpit-XP USB-Box's relay card switches all its
 * relays off by itself. */
const USB_BOX_CHAOS_INPUT = 12;

/** The purposes of inputs that time laps. */
const TIMING_PURPOSES: ReadonlySet<PinPurpose['kind']> = new Set([
  'sensor',
  'refuel_sensor',
  'refuel_entry',
  'refuel_exit',
  'timing_point',
  'trap_entry',
  'trap_exit',
]);

/** The pins: each names a device of the track and lies in its range, and
 * each output of a device is used once, but for a power relay that lanes
 * share (switched on at one level by all of them); a
 * Bepfe-Impulselektronik takes neither buttons nor refuel sensors; a real
 * main device needs a sensor on every lane and the inputs of every refuel
 * point, timing point and speed trap. Warnings: inputs with several
 * purposes, and pins in range that a device lacked for their use when last
 * seen. */
function wiringProblems(form: TrackForm, seen: SeenDevicePins): Problem[] {
  const problems: Problem[] = [];
  const real = realMain(form);
  form.lanes.forEach((lane, index) => {
    const number = index + 1;
    if (real && lane.sensor.number === null) {
      problems.push({ key: 'profiles.problem.sensor', params: { number } });
    }
    if (real && refuelPins(lane).some((pin) => pin.number === null)) {
      problems.push({ key: 'profiles.problem.refuel_inputs', params: { number } });
    }
    if (real && timingPins(lane).some((pin) => pin.number === null)) {
      problems.push({ key: 'profiles.problem.timing_inputs', params: { number } });
    }
    const whole = (value: NumberField) => value !== null && Number.isInteger(value) && value >= 1;
    if (lane.trap === 'sensors' && !whole(lane.trapDistanceCm)) {
      problems.push({ key: 'profiles.problem.trap_distance', params: { number } });
    }
    if (lane.trap === 'sector') {
      const sectors = lane.timingPoints.length + 1;
      if (lane.timingPoints.length === 0) {
        problems.push({ key: 'profiles.problem.trap_points', params: { number } });
      } else if (
        lane.trapSector === null ||
        !Number.isInteger(lane.trapSector) ||
        lane.trapSector < 1 ||
        lane.trapSector > sectors
      ) {
        problems.push({ key: 'profiles.problem.trap_sector', params: { number, max: sectors } });
      }
      if (!whole(lane.trapLengthCm)) {
        problems.push({ key: 'profiles.problem.trap_length', params: { number } });
      }
    }
  });
  const devices = new Map(form.devices.map((device) => [device.id, device]));
  /** What each pin is used for, by key. */
  const used = new Map<string, { device: string; pin: number; purposes: PinPurpose[] }>();
  /** The level of the power relay on each output used for one, by key. */
  const relays = new Map<string, Level>();
  const unknown = new Set<string>();
  /** The devices without pins that pins are on. */
  const pinless = new Set<string>();
  let unnamed = false;
  /** The OSRP devices whose pins are unknown, so no name can be told. */
  const unseen = new Set<DeviceForm>();
  /** The pins in range a device lacks, by device and use. */
  const missing: { device: DeviceForm; use: 'input' | 'output'; number: number }[] = [];
  for (const pin of trackPins(form)) {
    if (pin.number === null) continue;
    if (Number.isNaN(pin.number)) {
      const device = devices.get(pin.device);
      if (device && isOsrp(device.kind) && !seen[device.id]?.pins.length) unseen.add(device);
      else unnamed = true;
      continue;
    }
    const device = devices.get(pin.device);
    if (!device) {
      if (!unknown.has(pin.device)) {
        unknown.add(pin.device);
        problems.push({
          key: 'profiles.devices.problem.pin_device',
          params: { device: pin.device },
        });
      }
      continue;
    }
    const max = pinLimits(device.kind)[pin.use];
    const name = device.name.trim() || device.id;
    if (!hasLevels(device.kind) && pin.purpose.kind === 'refuel_sensor') {
      problems.push({
        key: 'profiles.problem.bepfe_refuel_sensor',
        params: { number: pin.purpose.lane, device: name },
      });
      continue;
    }
    if (!hasLevels(device.kind) && pin.purpose.kind === 'button') {
      problems.push({
        key: 'profiles.problem.bepfe_button',
        params: { number: pin.purpose.button, device: name },
      });
      continue;
    }
    if (device.kind === 'rpi_gpio' && !isGpioPin(pin.number)) {
      problems.push({
        key: 'profiles.devices.problem.gpio_pin',
        params: { device: name, pin: pin.number, min: RPI_GPIO_FIRST, max: RPI_GPIO_LAST },
      });
      continue;
    }
    if (max === 0) {
      if (!pinless.has(device.id)) {
        pinless.add(device.id);
        problems.push({ key: 'profiles.devices.problem.no_pins', params: { device: name } });
      }
      continue;
    }
    if (!(Number.isInteger(pin.number) && pin.number >= 1 && pin.number <= max)) {
      problems.push(rangeProblem(pin.purpose, name, max));
      continue;
    }
    const key = `${pin.device}\u0000${pin.use}\u0000${pin.number}`;
    const relay =
      pin.purpose.kind === 'power' ? form.lanes[pin.purpose.lane - 1].power.level : undefined;
    const shared = relays.get(key);
    const before = used.get(key);
    if (relay !== undefined && shared !== undefined) {
      // Lanes may share a relay, switched on at one level.
      if (relay !== shared && hasLevels(device.kind)) {
        problems.push({
          key: 'profiles.occupancy.problem.relay_levels',
          params: { device: name, output: pin.number },
        });
      }
    } else if (before && pin.use === 'input') {
      before.purposes.push(pin.purpose);
    } else if (before) {
      problems.push({
        key: 'profiles.occupancy.problem.output_twice',
        params: { device: name, output: pin.number },
      });
    } else {
      used.set(key, { device: name, pin: pin.number, purposes: [pin.purpose] });
      if (relay !== undefined) relays.set(key, relay);
      const pins = seen[pin.device]?.pins ?? [];
      if (pins.length > 0 && !pins.some((p) => p.number === pin.number && p[pin.use])) {
        missing.push({ device, use: pin.use, number: pin.number });
      }
    }
  }
  if (unnamed) problems.push({ key: 'profiles.problem.pin_name' });
  for (const device of unseen) {
    problems.push({
      key: 'profiles.problem.pin_names_unknown',
      params: { device: device.name.trim() || device.id },
    });
  }
  problems.push(...gpioProblems(form));
  // Only inputs collect more than one.
  for (const { device, pin, purposes } of used.values()) {
    if (purposes.length > 1) {
      problems.push({
        key: 'profiles.occupancy.warning.input_shared',
        params: { device, input: pin, uses: new TextList(purposes.map(purposeText)) },
        warning: true,
      });
    }
  }
  for (const device of form.devices) {
    const date = seen[device.id]?.seen ?? '';
    const name = device.name.trim() || device.id;
    const numbers = (use: 'input' | 'output') =>
      missing
        .filter((pin) => pin.device === device && pin.use === use)
        .map((pin) => pin.number)
        .sort((a, b) => a - b);
    for (const input of numbers('input')) {
      problems.push({
        key: 'profiles.occupancy.warning.input_missing',
        params: { device: name, input, date },
        warning: true,
      });
    }
    for (const output of numbers('output')) {
      problems.push({
        key: 'profiles.occupancy.warning.output_missing',
        params: { device: name, output, date },
        warning: true,
      });
    }
  }
  return problems;
}

/** What only the Raspberry Pi's own pins can have wrong: one that is to be
 * both an input and an output, and, as warnings, those that may have a
 * second job on the Pi. */
function gpioProblems(form: TrackForm): Problem[] {
  return form.devices
    .filter((device) => device.kind === 'rpi_gpio')
    .flatMap((device) => {
      const name = device.name.trim() || device.id;
      const pins = (use: 'input' | 'output') =>
        trackPins(form)
          .filter((pin) => pin.device === device.id && pin.use === use)
          .flatMap((pin) => (pin.number !== null && isGpioPin(pin.number) ? [pin.number] : []));
      const inputs = pins('input');
      const outputs = pins('output');
      const both = [...new Set(inputs)].filter((pin) => outputs.includes(pin));
      return [
        ...both.map((pin) => ({
          key: 'profiles.occupancy.problem.both_ways' as const,
          params: { device: name, pin },
        })),
        ...gpioJobs([...inputs, ...outputs]).map(({ job, pins: shared }) => ({
          key: `profiles.devices.warning.gpio_${job}` as const,
          params: { device: name, pins: shared.join(', ') },
          warning: true as const,
        })),
      ];
    });
}

/** The problem of a pin outside its device's range, by what it is for. */
function rangeProblem(purpose: PinPurpose, device: string, max: number): Problem {
  switch (purpose.kind) {
    case 'light_red':
    case 'light_amber':
    case 'light_green':
    case 'light_yellow':
      return {
        key: 'profiles.lights.problem.output',
        params: { number: purpose.light, device, max },
      };
    case 'button':
      return {
        key: 'profiles.devices.problem.button_input',
        params: { number: purpose.button, device, max },
      };
    case 'power':
      return {
        key: 'profiles.devices.problem.lane_output',
        params: { number: purpose.lane, device, max },
      };
    default:
      return {
        key: 'profiles.devices.problem.lane_input',
        params: { number: purpose.lane, device, max },
      };
  }
}

/** The tabs of the track profile form; the buttons (chaos and start) and
 * start lights only where a device has inputs and outputs to wire them to
 * (a Bepfe-Impulselektronik has none for either), the buttons also for a
 * Control Unit's start key, start lights also with an LED light. On a
 * Bepfe-Impulselektronik alone they show once there is one, to see or
 * remove it. */
export type TrackTab = 'general' | 'devices' | 'lanes' | 'buttons' | 'lights';

export function trackTabs(
  form: Pick<TrackForm, 'devices'> & Partial<Pick<TrackForm, 'buttons'>>,
): TrackTab[] {
  const wired = form.devices.some((device) => takesButtons(device.kind));
  const boxes = form.devices.filter((device) => device.kind === 'bepfe');
  const buttons = boxes.length > 0 && (form.buttons ?? []).length > 0;
  const lights = trackLights({ devices: boxes }).length > 0;
  return [
    'general',
    'devices',
    'lanes',
    ...(wired || buttons || onControlUnit(form) ? (['buttons'] as const) : []),
    ...(wired || lights || form.devices.some((device) => device.kind === 'adalight')
      ? (['lights'] as const)
      : []),
  ];
}

/** Whether a device of the track has pins to wire: any but the
 * simulator, which plays its sensors, buttons and lamps itself, and an LED
 * light and a Control Unit, which have none. */
export function hasWiredDevice(form: Pick<TrackForm, 'devices'>): boolean {
  return form.devices.some(
    (device) =>
      device.kind !== 'simulator' && device.kind !== 'adalight' && !isCarreraCu(device.kind),
  );
}

/** Which of the rows that only some lanes need the lane table shows:
 * each as soon as one lane needs it, and as many timing point rows as the
 * lane with the most. */
interface LaneRows {
  refuelSensor: boolean;
  refuelZone: boolean;
  trapSensors: boolean;
  trapSector: boolean;
  timingPoints: number;
}

export function laneRows(lanes: readonly LaneForm[]): LaneRows {
  return {
    refuelSensor: lanes.some((lane) => lane.refuel === 'sensor'),
    refuelZone: lanes.some((lane) => lane.refuel === 'zone'),
    trapSensors: lanes.some((lane) => lane.trap === 'sensors'),
    trapSector: lanes.some((lane) => lane.trap === 'sector'),
    timingPoints: Math.max(0, ...lanes.map((lane) => lane.timingPoints.length)),
  };
}
