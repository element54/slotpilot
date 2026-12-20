// Track and race profiles: their files, as schemas/ in the repository
// describes them and crates/slotpilot-store/src/profile.rs reads them (the
// types come from the service's specification, `api-types.ts`), and the
// forms that edit them. Files hold times in seconds; the forms show
// lap times in seconds and durations in minutes.

import type { components } from './api-types';
import type { MessageKey, Params } from './i18n';
import {
  controllerFile,
  hasPort,
  validBoxNumber,
  type ConnectionForm,
  type ConnectionKind,
} from './controllerConnection';
import {
  AMBER_LIGHTS,
  RED_LIGHTS,
  hasSlot,
  lampOf as slotOf,
  lampSlots,
  type LampSlot,
  type LightType,
} from './lamps';
import {
  LED_BAUDS,
  MAX_LEDS,
  hasLed,
  ledLightFile,
  ledLightForm,
  ledSize,
  newLedLight,
  wledBaud,
  type LedBaud,
  type LedLightForm,
} from './ledLight';
import { trackPins, type PinPurpose } from './occupancy';
import { OSRP_TCP_PORT, validHost, validTcpPort, validUid } from './osrp';
import { RPI_GPIO_FIRST, RPI_GPIO_LAST, gpioJobs, isGpioPin } from './rpiGpio';
import { scaleProblem } from './scale';
import type { PinName } from './wiring';

export const MAX_LANES = 16;
/** The most lanes a track whose main device is the simulator can have, as
 * many as it offers. */
export const SIMULATOR_LANES = 8;

type Schemas = components['schemas'];

export type Grid = TrackFile['grid'];

/** The highest input and output numbers a track profile may name. */
export const MAX_INPUT = 128;
export const MAX_OUTPUT = 128;
/** The Legacy Arduino Due has no input above 64. */
const LEGACY_MAX_INPUT = 64;
/** The legacy controllers have no output above 16. */
const LEGACY_MAX_OUTPUT = 16;
const USB_BOX_MAX_PIN = 16;
export { MAX_BOX_NUMBER, hasPort } from './controllerConnection';

/** The highest input and output numbers the controller may have; 0 for an
 * LED light, which has no pins. */
export function pinLimits(controller: ControllerFile['kind']): { input: number; output: number } {
  switch (controller) {
    case 'legacy_usb_box':
      return { input: USB_BOX_MAX_PIN, output: USB_BOX_MAX_PIN };
    case 'legacy_arduino_due':
      return { input: LEGACY_MAX_INPUT, output: LEGACY_MAX_OUTPUT };
    case 'rpi_gpio':
      return { input: RPI_GPIO_LAST, output: RPI_GPIO_LAST };
    case 'adalight':
      return { input: 0, output: 0 };
    default:
      return { input: MAX_INPUT, output: MAX_OUTPUT };
  }
}

export type Level = Schemas['TrackProfileLevel'];

/** A controller input and the level at which it counts as active. */
export type InputFile = Schemas['TrackProfileInput'];

/** A chaos input: a button pressed to pause, or a switch that pauses
 * while it is on and resumes when switched off (`kind` missing: a
 * button). */
type ChaosInputFile = Schemas['TrackProfileChaosInput'];

/** A controller output and the level that switches its load on. */
export type OutputFile = Schemas['TrackProfileOutput'];

export type LaneFile = Schemas['TrackProfileLane'];

/** A speed trap: two sensors of its own `distance_cm` apart (needed by the
 * legacy controller), or one of the lane's sectors, `length_cm` long. */
type SpeedTrapFile = Schemas['TrackProfileSpeedTrap'];

/** The most timing points a lane may have, as the service allows. */
export const MAX_TIMING_POINTS = 8;

/** Where a lane's car refuels: over the start/finish sensor, over a refuel
 * sensor of its own, in a refuel zone between an entry and an exit sensor,
 * or nowhere. The inputs are needed by the legacy controller. */
type LaneRefuelFile = Schemas['TrackProfileRefuel'];

type RefuelKind = LaneRefuelFile['kind'];

/** The kinds of refuel point, in the order the form offers them. */
export const REFUEL_KINDS: readonly RefuelKind[] = ['start_finish', 'sensor', 'zone', 'none'];

/** How the service connects to a device of the track. */
type ControllerFile = Schemas['TrackProfileController'];

/** A device of the track: its connection and the start lights on it. */
export type DeviceFile = Schemas['TrackProfileDevice'];

/** What happens when a device fails during a race: the race pauses, or
 * race control is only warned (no effect on the main device). */
export type OnFailure = NonNullable<DeviceFile['on_failure']>;

export type TrackFile = Schemas['TrackProfile'];

export { RED_LIGHTS };

/** The most devices a track profile may have, and the most start lights
 * all of them together, as the service allows. */
export const MAX_DEVICES = 16;
export const MAX_START_LIGHTS = 16;

/** A start light on a device's outputs; each lamp optional, at least one
 * needed. */
type StartLightFile = Schemas['TrackProfileStartLightOutputs'];

/** A lamp of a start light: an output of the light's device. */
export type LampFile = Schemas['TrackProfileLampOutput'];

type LengthFile = Schemas['RaceProfileLength'];

export type Finish = RaceFile['finish'];
/** How a race places its drivers: by distance, or by the smallest spread
 * of their lap times (a consistency race). */
export type RaceRanking = NonNullable<RaceFile['ranking']>;
type RunningLap = RaceFile['pause']['running_lap'];
export type RaceClock = RaceFile['pause']['race_clock'];
export type PracticeRanking = NonNullable<NonNullable<RaceFile['practice']>['ranking']>;
type QualifyingFormat = NonNullable<NonNullable<RaceFile['qualifying']>['format']>;
export type Rotation = Schemas['RaceProfileRotation'];
export type Seeding = Extract<MeetingFile, { format: 'heats_and_final' }>['seeding'];

/** A race with more drivers than lanes, driven in heats. */
type MeetingFile = NonNullable<RaceFile['meeting']>;

export type RaceFile = Schemas['RaceProfile'];

/** How the drivers of a team take turns. */
type DriverChangesFile = NonNullable<RaceFile['driver_changes']>;

/** What breaking a rule of driver changes brings. */
type BreachFile = Schemas['RaceProfileChangeBreach'];

/** A rule of driver changes in the form: on, its limit, and what breaking
 * it brings (`warn` or a penalty with its amount). */
export interface ChangeRuleForm {
  on: boolean;
  limit: NumberField;
  then: 'warn' | PenaltyFile['kind'];
  amount: NumberField;
}

/** Pit stops: which count, and the limits of a race. */
type PitStopsFile = NonNullable<RaceFile['pit_stops']>;

/** A penalty in a race profile; times in seconds. */
export type PenaltyFile = Schemas['RaceProfilePenalty'];

type PenaltiesFile = NonNullable<RaceFile['penalties']>;

/** A penalty in the form: its kind and amount (seconds or laps). */
export interface PenaltyForm {
  kind: PenaltyFile['kind'];
  amount: NumberField;
}

/** When the start lights count down; missing fields are on, a false start
 * aborts the countdown. */
type StartLightsFile = NonNullable<RaceFile['start_lights']>;

/** What a car passing start/finish while the lights are red means. */
type FalseStart = NonNullable<StartLightsFile['false_start']>;

/** How a start is given; see the race profile schema's `start_mode`. */
export type StartMode = Schemas['RaceProfileStartMode'];

/** The start mode of an occasion in the form, or none for a start at once. */
export type StartModeChoice = StartMode | 'none';

/** When start lights count down: before a race or heat, before a
 * qualifying run, or before resuming after a pause or chaos. */
export type StartOccasion = 'race' | 'qualifying' | 'resume';

const START_MODES: StartMode[] = [
  'f1',
  'traffic_light',
  'drag_sportsman',
  'drag_pro',
  'race_control',
  'le_mans',
];

/** The choices for an occasion's start mode, none first; a Le Mans start
 * only before a race, as the file allows. */
export function startModeChoices(occasion: StartOccasion): StartModeChoice[] {
  return ['none', ...START_MODES.filter((mode) => occasion === 'race' || mode !== 'le_mans')];
}

/** Fuel for races and practice; amounts in percent of a full tank. */
type FuelFile = NonNullable<RaceFile['fuel']>;

type RefuelFile = NonNullable<FuelFile['refuel']>;

type EmptyTankFile = NonNullable<FuelFile['empty_tank']>;
/** Tire wear for races and practice; levels in percent of new tires. */
type TiresFile = NonNullable<RaceFile['tires']>;
type WornFile = NonNullable<TiresFile['worn']>;
/** Fuel and tire wear by driving style. */
type DrivingStyleFile = NonNullable<RaceFile['driving_style']>;

type KnockoutFile = NonNullable<RaceFile['knockout']>;
type PursuitFile = NonNullable<RaceFile['pursuit']>;
export type PursuitOrder = PursuitFile['order'];
export type StyleReference = NonNullable<DrivingStyleFile['reference']>;
/** The service's defaults of a driving style section's numbers. */
const STYLE_DEFAULTS = { fast_factor: 1.5, slow_factor: 0.7, slow_percent: 20 } as const;
/** The most a factor of the driving style may be. */
export const MAX_STYLE_FACTOR = 10;
/** Rain for races and practice. */
type RainFile = NonNullable<RaceFile['rain']>;

/** A profile as the service lists it: its id and its file. */
export interface Profile<File> {
  id: string;
  profile: File;
  /** A track profile's logo: its address, `null` without one. */
  logo?: string | null;
}

/** A form field holding a number; `null` while empty. */
type NumberField = number | null;

/** A lamp of a start light as the form edits it, on the light's device;
 * `number` is `null` while nothing is wired and `NaN` while the field
 * holds text that names no pin (`pinFromText`), which `trackProblems`
 * reports. */
export interface LampForm {
  number: NumberField;
  level: Level;
}

/** An input or output as the form edits it: a lamp's fields and the id
 * of the device it is on (kept while nothing is wired). */
export interface PinForm extends LampForm {
  device: string;
}

/** A chaos input as the form edits it: a pin, and whether it is a switch
 * rather than a button. */
export interface ChaosForm extends PinForm {
  switch: boolean;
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
  chaos: ChaosForm;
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
  /** Chaos buttons without a lane; empty ones are left out. */
  chaosButtons: ChaosForm[];
  /** When a lane's sensor counts as bouncing: more than
   * `bounceRejections` passes rejected as too soon within `bounceLaps`
   * laps. */
  bounceRejections: NumberField;
  bounceLaps: NumberField;
}

/** The rule for bouncing sensors when a track profile names none. */
const BOUNCE_REJECTIONS = 2;
const BOUNCE_LAPS = 5;
/** The most rejections and laps of that rule. */
export const MAX_BOUNCE = 100;

/** A device as the form edits it: the connection's fields (of every
 * kind, those of kinds not chosen kept for switching back), what only a
 * track profile sets, and the start lights on its outputs. */
export interface DeviceForm extends ConnectionForm {
  /** Made from the name when the device is added (`deviceIdFrom`) and
   * never changed afterwards; pins refer to the device by it. */
  id: string;
  name: string;
  /** Whether its clock times the race; exactly one device is. */
  main: boolean;
  onFailure: OnFailure;
  /** Whether the simulator stops all cars at once, as a digital system,
   * instead of switching a relay per lane. */
  simHalts: boolean;
  /** Whether the simulator runs start lights of its own instead of the
   * service timing them. */
  simOwnLights: boolean;
  /** An LED light's speed, and whether it runs WLED and is switched to
   * it on connecting. */
  baud: LedBaud;
  switchWled: boolean;
  /** The start lights on its outputs; an LED light has none of them but
   * `ledLight`, which counts for that kind only. */
  startLights: StartLightForm[];
  ledLight: LedLightForm;
}

/** A start light on its device's outputs as the form edits it: its type,
 * five red and three amber slots whose empty ones are left out, green and
 * yellow. Only the lamps of its type count (`lampSlots`); the others stay
 * empty. */
export interface StartLightForm {
  type: LightType;
  red: LampForm[];
  /** A drag tree's ambers, from the top. */
  ambers: LampForm[];
  green: LampForm;
  yellow: LampForm;
  /** Whether yellow (a drag tree's ambers) flashes during a pause. */
  yellowBlinks: boolean;
}

/** A race profile as the form edits it. Fields of choices not taken keep
 * their values, so switching back restores them. */
export interface RaceForm {
  name: string;
  /** The denominator of 1:n; `null`: each car's own. */
  scale: NumberField;
  mode: 'laps' | 'time';
  laps: NumberField;
  durationMin: NumberField;
  finish: Finish;
  ranking: RaceRanking;
  /** A knock-out race; with heats and a final, a knock-out final. Kept,
   * but not written, under a race format that cannot knock out. */
  knockout: boolean;
  /** Whether a section of a knock-out race lasts laps of the leader or a
   * time. */
  knockoutEvery: 'laps' | 'time';
  knockoutLaps: NumberField;
  knockoutMin: NumberField;
  /** Laps of the section the leader still has when the last is warned. */
  knockoutWarnLaps: NumberField;
  /** Seconds before the end of a section the last is warned. */
  knockoutWarnS: NumberField;
  /** A pursuit start, every lane on a green of its own. Kept, but not
   * written, while the race is no lap race of one run by distance
   * ({@link pursuitAllowed}). */
  pursuit: boolean;
  pursuitOrder: PursuitOrder;
  /** The longest gap after the first start, in seconds. */
  pursuitMaxGapS: NumberField;
  /** Whether a lane loses its power once its driver has finished. */
  laneOffOn: boolean;
  /** Whether race control is told of a bouncing sensor. */
  bounceNotice: boolean;
  laneOffDelayS: NumberField;
  runningLap: RunningLap;
  raceClock: RaceClock;
  /** Whether the clock was chosen, by the user or in a stored profile;
   * until then it follows the race format ({@link chooseMeeting}). */
  raceClockChosen: boolean;
  practiceRanking: PracticeRanking;
  practiceLimited: boolean;
  practiceLimitMin: NumberField;
  qualifyingMode: 'laps' | 'time';
  qualifyingLaps: NumberField;
  qualifyingDurationMin: NumberField;
  qualifyingFormat: QualifyingFormat;
  /** Counting from 1. */
  qualifyingLane: NumberField;
  /** `none`: one driver per lane. */
  meeting: 'none' | MeetingFile['format'];
  meetingRotation: Rotation;
  meetingSeeding: Seeding;
  /** `none`: each group drives one heat. */
  meetingHeatRotation: 'none' | Rotation;
  /** Off: one finalist per lane. */
  meetingFinalistsLimited: boolean;
  meetingFinalists: NumberField;
  /** `none`: the final is one heat. */
  meetingFinalRotation: 'none' | Rotation;
  /** Races and practice with fuel. */
  fuel: boolean;
  /** Percent of a full tank per lap. */
  fuelConsumption: NumberField;
  /** Percent at which the tank counts as low. */
  fuelLow: NumberField;
  /** The tank levels (percent) at which drivers are reminded to refuel,
   * as typed: `remindersFromText` reads them. */
  fuelReminders: string;
  fuelRefuel: RefuelFile['mode'];
  /** Percent per second. */
  fuelRate: NumberField;
  /** Percent per stop. */
  fuelAmount: NumberField;
  fuelDelayS: NumberField;
  fuelEmpty: EmptyTankFile['mode'];
  fuelPenaltyS: NumberField;
  /** In a race in heats, drivers take their fuel to their next heat. */
  fuelCarried: boolean;
  /** Races and practice with tire wear. */
  tires: boolean;
  /** Percent of new tires per lap. */
  tireWear: NumberField;
  /** Below this percentage the tires are worn. */
  tireWornLevel: NumberField;
  /** The tire levels (percent) at which drivers are reminded to change,
   * as typed: `remindersFromText` reads them. */
  tireReminders: string;
  tireChangeS: NumberField;
  tireWorn: WornFile['mode'];
  tirePenaltyS: NumberField;
  tireRisingAtLevelS: NumberField;
  tireRisingAtZeroS: NumberField;
  tireWrongTypeS: NumberField;
  tireRainDryFactor: NumberField;
  /** In a race in heats, drivers take their tires to their next heat. */
  tireCarried: boolean;
  /** The fuel a lap uses follows the driving style. */
  styleFuel: boolean;
  /** The wear of the tires follows the driving style. */
  styleTires: boolean;
  styleReference: StyleReference;
  /** The factor at the reference's pace or faster. */
  styleFastFactor: NumberField;
  /** The factor from `styleSlowPercent` slower on. */
  styleSlowFactor: NumberField;
  styleSlowPercent: NumberField;
  /** Races and practice with rain. */
  rain: boolean;
  /** Rain at random besides race control's calls. */
  rainRandom: boolean;
  rainEveryMin: NumberField;
  /** Percent chance of rain at each draw. */
  rainChance: NumberField;
  rainShortestMin: NumberField;
  rainLongestMin: NumberField;
  rainWarningS: NumberField;
  /** Start lights in use. */
  startLights: boolean;
  lightsRace: StartModeChoice;
  lightsQualifying: StartModeChoice;
  lightsResume: StartModeChoice;
  lightsPower: boolean;
  lightsRollOutS: NumberField;
  lightsFalseStart: FalseStart;
  /** Seconds a car stands for a stop-and-go. */
  penaltyStandS: NumberField;
  /** Laps a driver has to serve a stop-and-go. */
  penaltyWithinLaps: NumberField;
  /** Seconds added for a stop-and-go not served. */
  penaltyReplacementS: NumberField;
  penaltyCatalog: ({ name: string } & PenaltyForm)[];
  /** Given for a false start; `none`: nothing. */
  penaltyFalseStart: 'none' | PenaltyFile['kind'];
  penaltyFalseStartAmount: NumberField;
  /** Given for pressing the lane's chaos button; `none`: nothing. */
  penaltyChaos: 'none' | PenaltyFile['kind'];
  penaltyChaosAmount: NumberField;
  /** Seconds a stop must last to count as a pit stop. */
  pitMinStandS: NumberField;
  /** A most of pit stops, and what any beyond bring. */
  pitMaxOn: boolean;
  pitMax: NumberField;
  pitMaxThen: 'no_refuel' | PenaltyFile['kind'];
  pitMaxAmount: NumberField;
  /** Pit stops required, and the penalty for each missing. */
  pitMinOn: boolean;
  pitMin: NumberField;
  pitMinPenalty: PenaltyFile['kind'];
  pitMinAmount: NumberField;
  /** Planned driver changes of teams: every so many minutes, warned so
   * many seconds before. */
  changePlanOn: boolean;
  changeEveryMin: NumberField;
  changeWarnS: NumberField;
  changeProcedure: 'on_track' | 'pit' | 'power_off';
  changeOffS: NumberField;
  /** Fewest changes; longest stint in minutes; least share in percent. */
  changeMinChanges: ChangeRuleForm;
  changeMaxStint: ChangeRuleForm;
  changeMinShare: ChangeRuleForm;
}

/** What is wrong with a form, as a text in the UI language. A warning
 * is shown but does not keep the form from being saved. */
export interface Problem {
  key: MessageKey;
  params?: Params;
  warning?: true;
}

/** The problems that keep a form from being saved: all but warnings. */
export function blocking(problems: Problem[]): Problem[] {
  return problems.filter((problem) => !problem.warning);
}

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

/** Seconds rounded to milliseconds, as the service keeps them. */
function roundSeconds(seconds: number): number {
  return Math.round(seconds * 1000) / 1000;
}

/** Whether `value` is a time the service accepts: at least 1 ms. */
function positiveSeconds(value: NumberField): value is number {
  return value !== null && Number.isFinite(value) && Math.round(value * 1000) >= 1;
}

function wholeAtLeastOne(value: NumberField): value is number {
  return value !== null && Number.isInteger(value) && value >= 1;
}

const minutes = (seconds: number) => seconds / 60;
const seconds = (minutes: number) => roundSeconds(minutes * 60);

// --- Tracks ------------------------------------------------------------------

/** Nothing wired on `device`; sensors and buttons usually pull their
 * input low. */
const unwired = (device: string): PinForm => ({ device, number: null, level: 'low' });

const noLamp = (): LampForm => ({ number: null, level: 'low' });

const noChaos = (device: string): ChaosForm => ({ ...unwired(device), switch: false });

const chaosForm = (device: string, input?: ChaosInputFile): ChaosForm => ({
  ...inputForm(device, input),
  switch: input?.kind === 'switch',
});

const chaosFile = (form: ChaosForm): ChaosInputFile | undefined => {
  const input = inputFile(form);
  return input && form.switch ? { ...input, kind: 'switch' } : input;
};

/** A pin read from the file; one not wired is on `device`. */
const inputForm = (device: string, pin?: InputFile): PinForm =>
  pin ? { device: pin.device, number: pin.input, level: pin.active } : unwired(device);

const outputForm = (device: string, pin?: OutputFile): PinForm =>
  pin ? { device: pin.device, number: pin.output, level: pin.on } : unwired(device);

const lampForm = (pin?: LampFile): LampForm =>
  pin ? { number: pin.output, level: pin.on } : noLamp();

/** A start light with no lamp wired yet. */
export function newStartLight(): StartLightForm {
  return startLightForm();
}

/** A light's form from the file; one without a type is five-light start
 * lights. */
function startLightForm(file?: StartLightFile): StartLightForm {
  const red = file?.red ?? [];
  const ambers = file?.ambers ?? [];
  return {
    type: file?.type ?? 'f1',
    red: Array.from({ length: RED_LIGHTS }, (_, index) => lampForm(red[index])),
    ambers: Array.from({ length: AMBER_LIGHTS }, (_, index) => lampForm(ambers[index])),
    green: lampForm(file?.green),
    yellow: lampForm(file?.yellow),
    yellowBlinks: file?.yellow_blinks ?? true,
  };
}

/** The lamp `slot` of a light. */
export function lampOf(light: StartLightForm, slot: LampSlot): LampForm {
  return slotOf(light, slot) ?? noLamp();
}

/** The light as one of `type`: the lamps the new type has keep their
 * outputs, the others are emptied. */
export function withLightType(light: StartLightForm, type: LightType): StartLightForm {
  const keep = (lamp: LampForm, slot: LampSlot) => (hasSlot(type, slot) ? lamp : noLamp());
  return {
    ...light,
    type,
    red: light.red.map((lamp, index) => keep(lamp, { color: 'red', index })),
    ambers: light.ambers.map((lamp, index) => keep(lamp, { color: 'amber', index })),
    green: keep(light.green, { color: 'green' }),
    yellow: keep(light.yellow, { color: 'yellow' }),
  };
}

/** The id of the device that pins not wired yet are on: the main
 * device, else the first; `''` without devices. */
export function defaultDevice(form: Pick<TrackForm, 'devices'>): string {
  return (form.devices.find((device) => device.main) ?? form.devices[0])?.id ?? '';
}

/** The device marked as the main device (the first, should several be). */
export function mainDevice(form: Pick<TrackForm, 'devices'>): DeviceForm | undefined {
  return form.devices.find((device) => device.main);
}

/** Whether the main device is real hardware (not the simulator), which
 * needs every lane's sensor and the inputs of what the lanes use. */
function realMain(form: TrackForm): boolean {
  const main = mainDevice(form);
  return main !== undefined && main.kind !== 'simulator';
}

function newLane(index: number, device: string): LaneForm {
  return {
    name: '',
    color: laneColors[index % laneColors.length],
    minLapS: DEFAULT_MIN_LAP_S,
    lengthCm: null,
    sensor: unwired(device),
    power: unwired(device),
    chaos: noChaos(device),
    refuel: 'start_finish',
    refuelSensor: unwired(device),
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

/** A device of `kind` with the fields of every other kind empty, not the
 * main device, pausing the race when it fails. */
export function newDeviceForm(id: string, name: string, kind: ConnectionKind): DeviceForm {
  return {
    id,
    name,
    main: false,
    onFailure: 'pause',
    kind,
    port: '',
    boxNumber: null,
    tcpBy: 'uid',
    host: '',
    tcpPort: null,
    uid: '',
    simHalts: false,
    simOwnLights: false,
    baud: LED_BAUDS[0],
    switchWled: false,
    startLights: [],
    ledLight: newLedLight(),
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
    chaosButtons: [],
    bounceRejections: BOUNCE_REJECTIONS,
    bounceLaps: BOUNCE_LAPS,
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
      chaos: chaosForm(device, lane.chaos_button),
      refuel: lane.refuel?.kind ?? 'start_finish',
      refuelSensor: inputForm(
        device,
        lane.refuel?.kind === 'sensor' ? lane.refuel.sensor : undefined,
      ),
      refuelEntry: inputForm(device, lane.refuel?.kind === 'zone' ? lane.refuel.entry : undefined),
      refuelExit: inputForm(device, lane.refuel?.kind === 'zone' ? lane.refuel.exit : undefined),
      ...timingForm(device, lane),
    })),
    devices,
    chaosButtons: (file.chaos_buttons ?? []).map((button) => chaosForm(device, button)),
    bounceRejections: file.sensor_bounce?.rejections ?? BOUNCE_REJECTIONS,
    bounceLaps: file.sensor_bounce?.laps ?? BOUNCE_LAPS,
  };
}

/** The fields of a device with the connection `connection` (a device
 * file's), e.g. to fill the connector test's fields. */
export function connectionFormFrom(connection: ControllerFile): DeviceForm {
  return deviceForm({ id: '', name: '', connection });
}

/** A device's form from its file. */
function deviceForm(file: DeviceFile): DeviceForm {
  const connection = file.connection;
  return {
    ...newDeviceForm(file.id, file.name, connection.kind),
    main: file.main === true,
    onFailure: file.on_failure ?? 'pause',
    port:
      connection.kind === 'legacy_arduino_due' ||
      connection.kind === 'osrp_serial' ||
      connection.kind === 'adalight'
        ? connection.port
        : '',
    boxNumber: connection.kind === 'legacy_usb_box' ? (connection.box_number ?? null) : null,
    ...tcpForm(connection),
    simHalts: connection.kind === 'simulator' && connection.halts === true,
    simOwnLights: connection.kind === 'simulator' && connection.own_start_lights === true,
    ...(connection.kind === 'adalight'
      ? { baud: connection.baud ?? LED_BAUDS[0], switchWled: connection.switch_wled === true }
      : {}),
    startLights: (file.start_lights ?? []).flatMap((light) =>
      light.kind === 'outputs' ? [startLightForm(light)] : [],
    ),
    ...ledLightOf(file),
  };
}

/** The LED light of a device that has one. */
function ledLightOf(file: DeviceFile): { ledLight?: LedLightForm } {
  const light = (file.start_lights ?? []).find((light) => light.kind === 'leds');
  return light ? { ledLight: ledLightForm(light) } : {};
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

const lampFile = (pin: LampForm): LampFile | undefined =>
  pin.number === null ? undefined : { output: pin.number, on: pin.level };

/** The file for a form without problems. */
export function trackFileFrom(form: TrackForm): TrackFile {
  const simulator = mainDevice(form)?.kind === 'simulator';
  return {
    format: 'slotpilot.track',
    version: 2,
    name: form.name.trim(),
    grid: form.grid,
    devices: form.devices.map(deviceFile),
    lanes: form.lanes.map((lane) => {
      const name = lane.name.trim();
      const sensor = inputFile(lane.sensor);
      const power = outputFile(lane.power);
      const chaos = chaosFile(lane.chaos);
      return {
        ...(name ? { name } : {}),
        color: lane.color.toLowerCase(),
        min_lap_s: roundSeconds(lane.minLapS ?? 0),
        ...(lane.lengthCm === null ? {} : { length_cm: lane.lengthCm }),
        ...(sensor ? { sensor } : {}),
        ...(power ? { power } : {}),
        ...(chaos ? { chaos_button: chaos } : {}),
        ...refuelFile(lane),
        ...timingFile(lane, simulator),
      };
    }),
    ...chaosButtonsFile(form.chaosButtons),
    ...(form.bounceRejections === BOUNCE_REJECTIONS && form.bounceLaps === BOUNCE_LAPS
      ? {}
      : {
          sensor_bounce: {
            rejections: form.bounceRejections ?? BOUNCE_REJECTIONS,
            laps: form.bounceLaps ?? BOUNCE_LAPS,
          },
        }),
  };
}

/** A device's file: `main` and `on_failure` only where they differ from
 * the default, start lights only if it has any. */
function deviceFile(device: DeviceForm): DeviceFile {
  const lights =
    device.kind === 'adalight'
      ? [ledLightFile(device.ledLight)]
      : device.startLights.map(startLightFile);
  return {
    id: device.id,
    name: device.name.trim(),
    ...(device.main ? { main: true } : {}),
    ...(device.onFailure === 'pause' ? {} : { on_failure: device.onFailure }),
    connection: connectionFile(device),
    ...(lights.length > 0 ? { start_lights: lights } : {}),
  };
}

/** A start light's file: only the lamps its type has, the reds and
 * ambers in order with empty ones left out, the type only if it is not
 * five-light start lights, and whether yellow blinks only when it does not. */
function startLightFile(form: StartLightForm): StartLightFile {
  const wired = (slot: LampSlot) =>
    hasSlot(form.type, slot) ? lampFile(lampOf(form, slot)) : undefined;
  const red = form.red
    .map((_, index) => wired({ color: 'red', index }))
    .filter((pin) => pin !== undefined);
  const ambers = form.ambers
    .map((_, index) => wired({ color: 'amber', index }))
    .filter((pin) => pin !== undefined);
  const green = wired({ color: 'green' });
  const yellow = wired({ color: 'yellow' });
  return {
    kind: 'outputs',
    ...(form.type === 'f1' ? {} : { type: form.type }),
    ...(red.length > 0 ? { red } : {}),
    ...(ambers.length > 0 ? { ambers } : {}),
    ...(green ? { green } : {}),
    ...(yellow ? { yellow } : {}),
    ...(form.yellowBlinks ? {} : { yellow_blinks: false }),
  } as StartLightFile;
}

/** Whether a start light has at least one lamp of its type wired. */
export function hasLamp(light: StartLightForm): boolean {
  return lampSlots(light.type).some((slot) => lampOf(light, slot).number !== null);
}

/** The fields of an OSRP device on the network or over Bluetooth LE. */
function tcpForm(
  controller: ControllerFile,
): Pick<DeviceForm, 'tcpBy' | 'host' | 'tcpPort' | 'uid'> {
  if (controller.kind === 'osrp_ble') {
    return { tcpBy: 'uid', host: '', tcpPort: null, uid: controller.uid };
  }
  if (controller.kind !== 'osrp_tcp') return { tcpBy: 'uid', host: '', tcpPort: null, uid: '' };
  return 'uid' in controller
    ? { tcpBy: 'uid', host: '', tcpPort: null, uid: controller.uid }
    : { tcpBy: 'address', host: controller.host, tcpPort: controller.port ?? null, uid: '' };
}

/** A device's connection, with what only a track profile sets: the
 * simulator's options and an LED light's speed unless the usual. An OSRP
 * device's `watchdog_s` of older profiles is left out. */
export function connectionFile(device: DeviceForm): ControllerFile {
  if (device.kind === 'simulator') {
    return {
      kind: 'simulator',
      ...(device.simHalts ? { halts: true } : {}),
      ...(device.simOwnLights ? { own_start_lights: true } : {}),
    };
  }
  const controller = controllerFile(device);
  if (controller.kind === 'adalight') {
    return {
      ...controller,
      ...(device.baud === LED_BAUDS[0] ? {} : { baud: device.baud }),
      ...(device.switchWled ? { switch_wled: true } : {}),
    };
  }
  return controller;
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
      i !== index || lane.timingPoints.length >= MAX_TIMING_POINTS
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

function chaosButtonsFile(buttons: ChaosForm[]): Pick<TrackFile, 'chaos_buttons'> {
  const wired = buttons.map(chaosFile).filter((pin) => pin !== undefined);
  return wired.length > 0 ? { chaos_buttons: wired } : {};
}

/** Adds a chaos button without a lane, not yet wired. */
export function addChaosButton(form: TrackForm): TrackForm {
  return { ...form, chaosButtons: [...form.chaosButtons, noChaos(defaultDevice(form))] };
}

export function removeChaosButton(form: TrackForm, index: number): TrackForm {
  return { ...form, chaosButtons: form.chaosButtons.filter((_, i) => i !== index) };
}

/** A start light of the track, with the device it is on: `index` its
 * place among the device's lights, `number` its place among all the
 * track's lights (counting from 1), as the start lights tab lists them. */
export interface TrackLight {
  device: DeviceForm;
  index: number;
  number: number;
  /** `null` for the LEDs of an LED light (`device.ledLight`). */
  light: StartLightForm | null;
}

/** Every start light of the track, device by device in their order. */
export function trackLights(form: Pick<TrackForm, 'devices'>): TrackLight[] {
  let number = 0;
  return form.devices.flatMap((device): TrackLight[] =>
    device.kind === 'adalight'
      ? [{ device, index: 0, number: ++number, light: null }]
      : device.startLights.map((light, index) => ({ device, index, number: ++number, light })),
  );
}

/** Adds a start light without lamps to the device with the id `device`;
 * none beyond `MAX_START_LIGHTS` over all devices. */
export function addStartLight(form: TrackForm, device: string): TrackForm {
  if (trackLights(form).length >= MAX_START_LIGHTS) return form;
  return {
    ...form,
    devices: form.devices.map((d) =>
      d.id === device ? { ...d, startLights: [...d.startLights, newStartLight()] } : d,
    ),
  };
}

/** Removes start light `index` (from 0) of the device with the id
 * `device`. */
export function removeStartLight(form: TrackForm, device: string, index: number): TrackForm {
  return {
    ...form,
    devices: form.devices.map((d) =>
      d.id === device ? { ...d, startLights: d.startLights.filter((_, i) => i !== index) } : d,
    ),
  };
}

/** Adds a lane after the last, in a colour no lane has yet; at most
 * `MAX_LANES`. */
export function addLane(form: TrackForm): TrackForm {
  if (form.lanes.length >= MAX_LANES) return form;
  const used = new Set(form.lanes.map((lane) => lane.color.toLowerCase()));
  const color = laneColors.find((c) => !used.has(c)) ?? laneColors[0];
  const last = form.lanes[form.lanes.length - 1];
  const lane = {
    ...newLane(form.lanes.length, defaultDevice(form)),
    color,
    minLapS: last?.minLapS ?? DEFAULT_MIN_LAP_S,
    lengthCm: last?.lengthCm ?? null,
  };
  return { ...form, lanes: [...form.lanes, lane] };
}

/** Removes the lane at `index`; at least one stays. */
export function removeLane(form: TrackForm, index: number): TrackForm {
  if (form.lanes.length <= 1) return form;
  return { ...form, lanes: form.lanes.filter((_, i) => i !== index) };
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
  problems.push(...deviceProblems(form));
  problems.push(...lightProblems(form));
  problems.push(...wiringProblems(form, seen));
  problems.push(...roleProblems(form));
  return problems;
}

/** Whether a device of the kind has a clock of its own, so that it can
 * be the main device; every kind but the LED light has one. */
export function hasClock(kind: ConnectionKind): boolean {
  return CLOCKS[kind];
}

/** Which kinds of device have a clock (a kind the API adds and this
 * misses fails the type check). */
const CLOCKS = {
  simulator: true,
  legacy_arduino_due: true,
  legacy_usb_box: true,
  osrp_serial: true,
  osrp_tcp: true,
  osrp_ble: true,
  rpi_gpio: true,
  adalight: false,
} satisfies Record<ConnectionKind, boolean>;

/** What a device id must look like, as the track schema states. */
export const DEVICE_ID = /^[a-z0-9][a-z0-9_-]{0,31}$/;

/** The devices: 1 to `MAX_DEVICES`, ids valid and unique, names not
 * blank and unique in any case, exactly one main device with a clock, at
 * most one simulator, each device's connection fields, and no two devices
 * on the same connection. */
function deviceProblems(form: TrackForm): Problem[] {
  const problems: Problem[] = [];
  const devices = form.devices;
  if (devices.length < 1 || devices.length > MAX_DEVICES) {
    problems.push({ key: 'profiles.devices.problem.count', params: { max: MAX_DEVICES } });
  }
  const ids = new Set<string>();
  const names = new Set<string>();
  devices.forEach((device, index) => {
    const name = device.name.trim();
    if (!DEVICE_ID.test(device.id)) {
      problems.push({ key: 'profiles.devices.problem.id', params: { id: device.id } });
    } else if (ids.has(device.id)) {
      problems.push({ key: 'profiles.devices.problem.id_twice', params: { id: device.id } });
    }
    ids.add(device.id);
    if (name === '') {
      problems.push({ key: 'profiles.devices.problem.name', params: { number: index + 1 } });
    } else if (names.has(name.toLowerCase())) {
      problems.push({ key: 'profiles.devices.problem.name_twice', params: { name } });
    }
    names.add(name.toLowerCase());
  });
  const mains = devices.filter((device) => device.main);
  if (devices.length > 0 && mains.length !== 1) {
    problems.push({ key: 'profiles.devices.problem.main' });
  }
  for (const main of mains) {
    if (!hasClock(main.kind)) {
      problems.push({ key: 'profiles.devices.problem.main_clock', params: { device: main.name } });
    }
  }
  if (devices.filter((device) => device.kind === 'simulator').length > 1) {
    problems.push({ key: 'profiles.devices.problem.simulators' });
  }
  for (const device of devices) problems.push(...connectionProblems(device));
  problems.push(...sharedConnections(devices));
  return problems;
}

/** What a device connects through, as far as two devices could clash on
 * it: the serial port, the USB box's number (any box when none is set),
 * the OSRP uid (by Bluetooth or the network alike), the network address
 * with its port or the Raspberry Pi's own pins; `null` for the simulator (reported apart) and for fields
 * still empty. */
function connectionTarget(device: DeviceForm): string | null {
  switch (device.kind) {
    case 'simulator':
      return null;
    case 'rpi_gpio':
      return 'gpio';
    case 'legacy_usb_box':
      return `box:${device.boxNumber ?? 'any'}`;
    case 'osrp_ble':
      return uidTarget(device.uid);
    case 'osrp_tcp': {
      if (device.tcpBy === 'uid') return uidTarget(device.uid);
      const host = device.host.trim().toLowerCase();
      return host === '' ? null : `tcp:${host}:${device.tcpPort ?? OSRP_TCP_PORT}`;
    }
  }
  const port = device.port.trim();
  return hasPort(device.kind) && port !== '' ? `port:${port}` : null;
}

function uidTarget(uid: string): string | null {
  const trimmed = uid.trim().toUpperCase();
  return trimmed === '' ? null : `uid:${trimmed}`;
}

/** Each device on the same connection as one before it, naming both. */
function sharedConnections(devices: readonly DeviceForm[]): Problem[] {
  const problems: Problem[] = [];
  const first = new Map<string, DeviceForm>();
  for (const device of devices) {
    const target = connectionTarget(device);
    if (target === null) continue;
    const other = first.get(target);
    if (other) {
      problems.push({
        key: 'profiles.devices.problem.same_connection',
        params: { device: device.name.trim() || device.id, other: other.name.trim() || other.id },
      });
    } else {
      first.set(target, device);
    }
  }
  return problems;
}

/** What each device may carry: a device switching lane power must pause
 * the run when it fails, and a speed trap's two sensors and a refuel
 * zone's entry and exit are on one device, which times both. Warnings:
 * inputs that time laps (start/finish and refuel sensors, timing points,
 * speed traps) on a Legacy USB-Box other than the main device, whose clock
 * is matched to the main device's only roughly; input 12 of a Legacy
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
  const chaos = new Set<string>();
  const cutting = new Set<string>();
  for (const pin of trackPins(form)) {
    if (pin.number === null || Number.isNaN(pin.number) || !devices.has(pin.device)) continue;
    const forChaos = pin.purpose.kind === 'chaos' || pin.purpose.kind === 'chaos_button';
    if (pin.use === 'input' && pin.number === USB_BOX_CHAOS_INPUT && !forChaos) {
      cutting.add(pin.device);
    }
    if (TIMING_PURPOSES.has(pin.purpose.kind)) {
      if (main && pin.device !== main.id) timed.add(pin.device);
    } else if (pin.purpose.kind === 'power') {
      relays.add(pin.device);
    } else if (forChaos) {
      chaos.add(pin.device);
    }
  }
  const lanes = form.lanes
    .map((lane, index) => ({ lane, number: index + 1 }))
    .filter(
      ({ lane }) =>
        lane.chaos.number !== null &&
        lane.power.number !== null &&
        lane.chaos.device !== lane.power.device &&
        devices.has(lane.chaos.device) &&
        devices.has(lane.power.device),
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
    if (timed.has(device.id) && device.kind === 'legacy_usb_box') {
      warnings.push({ key: 'profiles.devices.warning.usb_box_timing', params, warning: true });
    }
    if (cutting.has(device.id) && device.kind === 'legacy_usb_box') {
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

/** The input with which the Legacy USB-Box's relay card switches all its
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

/** What is missing from a device's connection fields: the legacy
 * controller's port, the USB box's box number, an OSRP device's address
 * or uid; or a speed WLED lacks. */
function connectionProblems(device: DeviceForm): Problem[] {
  const problems: Problem[] = [];
  const params = { device: device.name.trim() || device.id };
  if (hasPort(device.kind) && !device.port.trim()) {
    problems.push({ key: 'profiles.devices.problem.port', params });
  }
  if (device.kind === 'osrp_tcp') {
    if (device.tcpBy === 'uid') {
      if (!validUid(device.uid)) problems.push({ key: 'profiles.devices.problem.uid', params });
    } else {
      if (!validHost(device.host)) problems.push({ key: 'profiles.devices.problem.host', params });
      if (!validTcpPort(device.tcpPort)) {
        problems.push({ key: 'profiles.devices.problem.tcp_port', params });
      }
    }
  }
  if (device.kind === 'osrp_ble' && !validUid(device.uid)) {
    problems.push({ key: 'profiles.devices.problem.uid', params });
  }
  if (device.kind === 'legacy_usb_box' && !validBoxNumber(device.boxNumber)) {
    problems.push({ key: 'profiles.devices.problem.box_number', params });
  }
  if (device.kind === 'adalight' && device.switchWled && !wledBaud(device.baud)) {
    problems.push({ key: 'profiles.devices.problem.wled_baud', params });
  }
  return problems;
}

/** The start lights: at most `MAX_START_LIGHTS` over all devices, each
 * with at least one lamp (the form has room for no more than five reds),
 * an LED light also with a size and brightness the service takes. */
function lightProblems(form: TrackForm): Problem[] {
  const problems: Problem[] = [];
  const lights = trackLights(form);
  if (lights.length > MAX_START_LIGHTS) {
    problems.push({ key: 'profiles.lights.problem.count', params: { max: MAX_START_LIGHTS } });
  }
  for (const { device, number, light } of lights) {
    if (light === null) {
      const { brightness } = device.ledLight;
      if (ledSize(device.ledLight) === null) {
        problems.push({
          key: 'profiles.lights.problem.leds',
          params: { number, max: MAX_LEDS },
        });
      } else if (!hasLed(device.ledLight)) {
        problems.push({ key: 'profiles.lights.problem.no_led', params: { number } });
      }
      if (
        brightness === null ||
        !Number.isInteger(brightness) ||
        brightness < 1 ||
        brightness > 100
      ) {
        problems.push({ key: 'profiles.lights.problem.brightness', params: { number } });
      }
    } else if (!hasLamp(light))
      problems.push({ key: 'profiles.lights.problem.no_lamp', params: { number } });
  }
  return problems;
}

/** The pins: each names a device of the track and lies in its range, and
 * each pin of a device is used once; a real main device needs a sensor on
 * every lane and the inputs of every refuel point, timing point and speed
 * trap. Pins in range that a device lacked for their use when last seen
 * are warnings. */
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
  const used = new Set<string>();
  const unknown = new Set<string>();
  /** The devices without pins that pins are on. */
  const pinless = new Set<string>();
  let unnamed = false;
  /** The pins in range a device lacks, by device and use. */
  const missing: { device: DeviceForm; use: 'input' | 'output'; number: number }[] = [];
  for (const pin of trackPins(form)) {
    if (pin.number === null) continue;
    if (Number.isNaN(pin.number)) {
      unnamed = true;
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
    if (used.has(key)) {
      problems.push(
        pin.use === 'input'
          ? {
              key: 'profiles.occupancy.problem.input_twice',
              params: { device: name, input: pin.number },
            }
          : {
              key: 'profiles.occupancy.problem.output_twice',
              params: { device: name, output: pin.number },
            },
      );
    } else {
      used.add(key);
      const pins = seen[pin.device]?.pins ?? [];
      if (pins.length > 0 && !pins.some((p) => p.number === pin.number && p[pin.use])) {
        missing.push({ device, use: pin.use, number: pin.number });
      }
    }
  }
  if (unnamed) problems.push({ key: 'profiles.problem.pin_name' });
  problems.push(...gpioProblems(form));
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
    case 'chaos_button':
      return { key: 'profiles.devices.problem.chaos_input', params: { device, max } };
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

// --- Races -------------------------------------------------------------------

/** How long after a driver finished their lane goes off unless the profile
 * says otherwise, and the longest it may take, in seconds. */
const LANE_OFF_DELAY_S = 2;
export const LANE_OFF_DELAY_MAX_S = 60;

/** A new race's length: 10 laps, or 5 minutes. */
const RACE_LAPS = 10;
const RACE_MIN = 5;

/** A knock-out race's defaults: one out every 5 laps of the leader, or
 * every 2 minutes, warned a lap or 30 seconds before. */
const KNOCKOUT_LAPS = 5;
const KNOCKOUT_MIN = 2;
const KNOCKOUT_WARN_LAPS = 1;
const KNOCKOUT_WARN_S = 30;

/** Whether the form makes a knock-out race of one driver per lane. */
export function knockoutRace(form: Pick<RaceForm, 'knockout' | 'meeting'>): boolean {
  return form.knockout && form.meeting === 'none';
}

/** Whether the form knocks drivers out: a knock-out race, or a knock-out
 * final of a race in heats. A rotation or a tournament bracket never does. */
export function knocksOut(form: Pick<RaceForm, 'knockout' | 'meeting'>): boolean {
  return form.knockout && (form.meeting === 'none' || form.meeting === 'heats_and_final');
}

/** Whether the form places by distance whatever its ranking says: a
 * knock-out race (by going out) and a tournament bracket (its duels). */
export function placesByDistance(form: Pick<RaceForm, 'knockout' | 'meeting'>): boolean {
  return knocksOut(form) || form.meeting === 'bracket';
}

/** The race format the form's first choice shows: laps, time, or a
 * knock-out race (only without heats, whose final has a choice of its own). */
export function raceFormat(form: RaceForm): 'laps' | 'time' | 'knockout' {
  return knockoutRace(form) ? 'knockout' : form.mode;
}

/** Sets the race format chosen in the first choice. */
export function chooseRaceFormat(form: RaceForm, format: 'laps' | 'time' | 'knockout') {
  if (format === 'knockout') {
    form.knockout = true;
    return;
  }
  form.knockout = false;
  form.mode = format;
}

/** A pursuit start's default cap, as the service has it, and the longest
 * it takes, in seconds. */
const PURSUIT_MAX_GAP_DEFAULT_S = 30;
export const PURSUIT_MAX_GAP_S = 300;

/** Whether the form's race may start in pursuit: a lap race of one run
 * (no heats, no knock-out) ranked by distance. */
export function pursuitAllowed(
  form: Pick<RaceForm, 'mode' | 'knockout' | 'meeting' | 'ranking'>,
): boolean {
  return (
    form.mode === 'laps' &&
    form.meeting === 'none' &&
    !knockoutRace(form) &&
    form.ranking === 'distance'
  );
}

function pursuitForm(file: PursuitFile | null | undefined): Partial<RaceForm> {
  if (!file) return {};
  return {
    pursuit: true,
    pursuitOrder: file.order,
    pursuitMaxGapS: file.max_gap_s ?? PURSUIT_MAX_GAP_DEFAULT_S,
  };
}

function pursuitFile(form: RaceForm): PursuitFile | null {
  if (!form.pursuit || !pursuitAllowed(form)) return null;
  return { order: form.pursuitOrder, max_gap_s: roundSeconds(form.pursuitMaxGapS ?? 0) };
}

function pursuitProblems(form: RaceForm): Problem[] {
  if (!form.pursuit || !pursuitAllowed(form)) return [];
  const gap = form.pursuitMaxGapS;
  if (positiveSeconds(gap) && roundSeconds(gap) <= PURSUIT_MAX_GAP_S) return [];
  return [{ key: 'profiles.pursuit.problem.max_gap', params: { max: PURSUIT_MAX_GAP_S } }];
}

function knockoutForm(file: KnockoutFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return {};
  return {
    knockout: true,
    knockoutEvery: file.every.kind,
    knockoutLaps: file.every.kind === 'laps' ? file.every.laps : form.knockoutLaps,
    knockoutMin: file.every.kind === 'time' ? minutes(file.every.duration_s) : form.knockoutMin,
    knockoutWarnLaps: file.warn_laps ?? KNOCKOUT_WARN_LAPS,
    knockoutWarnS: file.warn_s ?? KNOCKOUT_WARN_S,
  };
}

/** Whether `value` is a warning in laps the service takes. */
function warnLapsValid(value: NumberField): value is number {
  return value !== null && Number.isInteger(value) && value >= 0;
}

/** The knock-out of the file. Only the warning of the kind of section
 * chosen is shown and checked: the other, if the service would not take
 * it, is written as its default. */
function knockoutFile(form: RaceForm): KnockoutFile | null {
  if (!knocksOut(form)) return null;
  const warnLaps = form.knockoutWarnLaps;
  const warnS = form.knockoutWarnS;
  return {
    every: length(form.knockoutEvery, form.knockoutLaps, form.knockoutMin),
    warn_laps: warnLapsValid(warnLaps) ? warnLaps : KNOCKOUT_WARN_LAPS,
    warn_s: warnS !== null && zeroOrMoreSeconds(warnS) ? roundSeconds(warnS) : KNOCKOUT_WARN_S,
  };
}

function knockoutProblems(form: RaceForm): Problem[] {
  if (!knocksOut(form)) return [];
  const problems: Problem[] = [];
  if (lengthProblem(form.knockoutEvery, form.knockoutLaps, form.knockoutMin)) {
    problems.push({
      key:
        form.knockoutEvery === 'laps'
          ? 'profiles.problem.knockout_laps'
          : 'profiles.problem.knockout_time',
    });
  }
  if (form.knockoutEvery === 'laps' && !warnLapsValid(form.knockoutWarnLaps)) {
    problems.push({ key: 'profiles.problem.knockout_warning' });
  }
  if (form.knockoutEvery === 'time' && !zeroOrMoreSeconds(form.knockoutWarnS)) {
    problems.push({ key: 'profiles.problem.knockout_warning' });
  }
  if (form.meeting === 'heats_and_final' && form.meetingFinalRotation !== 'none') {
    problems.push({ key: 'profiles.problem.knockout_final_rotation' });
  }
  return problems;
}

export function newRaceForm(): RaceForm {
  return {
    name: '',
    scale: null,
    mode: 'laps',
    laps: RACE_LAPS,
    durationMin: RACE_MIN,
    finish: 'each_driver',
    ranking: 'distance',
    knockout: false,
    knockoutEvery: 'laps',
    knockoutLaps: KNOCKOUT_LAPS,
    knockoutMin: KNOCKOUT_MIN,
    knockoutWarnLaps: KNOCKOUT_WARN_LAPS,
    knockoutWarnS: KNOCKOUT_WARN_S,
    pursuit: false,
    pursuitOrder: 'pursuit',
    pursuitMaxGapS: PURSUIT_MAX_GAP_DEFAULT_S,
    laneOffOn: false,
    laneOffDelayS: LANE_OFF_DELAY_S,
    bounceNotice: true,
    runningLap: 'continue',
    raceClock: 'runs',
    raceClockChosen: false,
    practiceRanking: 'best_lap',
    practiceLimited: false,
    practiceLimitMin: 10,
    qualifyingMode: 'time',
    qualifyingLaps: 5,
    qualifyingDurationMin: 2,
    qualifyingFormat: 'simultaneous',
    qualifyingLane: 1,
    meeting: 'none',
    meetingRotation: 'sequential',
    meetingSeeding: 'consecutive',
    meetingHeatRotation: 'none',
    meetingFinalistsLimited: false,
    meetingFinalists: 2,
    meetingFinalRotation: 'none',
    fuel: true,
    fuelConsumption: 2.5,
    fuelLow: 20,
    fuelReminders: '20, 10, 5',
    fuelRefuel: 'rate',
    fuelRate: 15,
    fuelAmount: 50,
    fuelDelayS: 2,
    fuelEmpty: 'laps_do_not_count',
    fuelPenaltyS: 5,
    fuelCarried: true,
    tires: false,
    tireWear: 2,
    tireWornLevel: 20,
    tireReminders: '30, 20, 10',
    tireChangeS: 5,
    tireWorn: 'rising_penalty',
    tirePenaltyS: 1,
    tireRisingAtLevelS: 0.2,
    tireRisingAtZeroS: 1,
    tireWrongTypeS: 1,
    tireRainDryFactor: 3,
    tireCarried: true,
    styleFuel: false,
    styleTires: false,
    styleReference: 'own_best',
    styleFastFactor: STYLE_DEFAULTS.fast_factor,
    styleSlowFactor: STYLE_DEFAULTS.slow_factor,
    styleSlowPercent: STYLE_DEFAULTS.slow_percent,
    rain: false,
    rainRandom: true,
    rainEveryMin: 5,
    rainChance: 20,
    rainShortestMin: 2,
    rainLongestMin: 5,
    rainWarningS: 30,
    startLights: true,
    lightsRace: 'f1',
    lightsQualifying: 'f1',
    lightsResume: 'none',
    lightsPower: true,
    lightsRollOutS: 2,
    lightsFalseStart: 'abort',
    penaltyStandS: STOP_AND_GO.stand_s,
    penaltyWithinLaps: STOP_AND_GO.within_laps,
    penaltyReplacementS: STOP_AND_GO.replacement_s,
    penaltyCatalog: [],
    penaltyFalseStart: 'none',
    penaltyFalseStartAmount: 5,
    penaltyChaos: 'none',
    penaltyChaosAmount: 5,
    pitMinStandS: 1,
    pitMaxOn: false,
    pitMax: 3,
    pitMaxThen: 'no_refuel',
    pitMaxAmount: 5,
    pitMinOn: false,
    pitMin: 1,
    pitMinPenalty: 'time',
    pitMinAmount: 10,
    changePlanOn: false,
    changeEveryMin: 15,
    changeWarnS: 60,
    changeProcedure: 'on_track',
    changeOffS: 5,
    changeMinChanges: { on: false, limit: 1, then: 'warn', amount: 10 },
    changeMaxStint: { on: false, limit: 20, then: 'warn', amount: 10 },
    changeMinShare: { on: false, limit: 20, then: 'warn', amount: 10 },
  };
}

/** How a stop-and-go is served unless the profile says otherwise. */
const STOP_AND_GO = { stand_s: 5, within_laps: 3, replacement_s: 20 };

function penaltyForm(file: PenaltyFile): PenaltyForm {
  switch (file.kind) {
    case 'time':
      return { kind: 'time', amount: file.time_s };
    case 'laps':
      return { kind: 'laps', amount: file.laps };
    default:
      return { kind: file.kind, amount: null };
  }
}

/** The penalty of a form without problems. */
function penaltyFile(form: PenaltyForm): PenaltyFile {
  switch (form.kind) {
    case 'time':
      return { kind: 'time', time_s: roundSeconds(form.amount ?? 0) };
    case 'laps':
      return { kind: 'laps', laps: form.amount ?? 0 };
    default:
      return { kind: form.kind };
  }
}

function penaltyAmountOk(form: PenaltyForm): boolean {
  switch (form.kind) {
    case 'time':
      return positiveSeconds(form.amount);
    case 'laps':
      return wholeAtLeastOne(form.amount);
    default:
      return true;
  }
}

function penaltiesForm(file: PenaltiesFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return {};
  const auto = (penalty: PenaltyFile | null | undefined, amount: NumberField) =>
    penalty ? penaltyForm(penalty) : { kind: 'none' as const, amount };
  const falseStart = auto(file.false_start, form.penaltyFalseStartAmount);
  const chaos = auto(file.chaos, form.penaltyChaosAmount);
  return {
    penaltyStandS: file.stop_and_go?.stand_s ?? STOP_AND_GO.stand_s,
    penaltyWithinLaps: file.stop_and_go?.within_laps ?? STOP_AND_GO.within_laps,
    penaltyReplacementS: file.stop_and_go?.replacement_s ?? STOP_AND_GO.replacement_s,
    penaltyCatalog: (file.catalog ?? []).map((named) => ({
      name: named.name,
      ...penaltyForm(named.penalty),
    })),
    penaltyFalseStart: falseStart.kind,
    penaltyFalseStartAmount: falseStart.amount ?? form.penaltyFalseStartAmount,
    penaltyChaos: chaos.kind,
    penaltyChaosAmount: chaos.amount ?? form.penaltyChaosAmount,
  };
}

/** The penalties section, or `null` while everything is as by default. */
function penaltiesFile(form: RaceForm): PenaltiesFile | null {
  const stop_and_go = {
    stand_s: roundSeconds(form.penaltyStandS ?? STOP_AND_GO.stand_s),
    within_laps: form.penaltyWithinLaps ?? STOP_AND_GO.within_laps,
    replacement_s: roundSeconds(form.penaltyReplacementS ?? STOP_AND_GO.replacement_s),
  };
  const auto = (kind: RaceForm['penaltyFalseStart'], amount: NumberField) =>
    kind === 'none' ? null : penaltyFile({ kind, amount });
  const file = {
    stop_and_go,
    catalog: form.penaltyCatalog.map((named) => ({
      name: named.name.trim(),
      penalty: penaltyFile(named),
    })),
    false_start: auto(form.penaltyFalseStart, form.penaltyFalseStartAmount),
    chaos: auto(form.penaltyChaos, form.penaltyChaosAmount),
  };
  const isDefault =
    JSON.stringify(stop_and_go) === JSON.stringify(STOP_AND_GO) &&
    file.catalog.length === 0 &&
    file.false_start === null &&
    file.chaos === null;
  return isDefault ? null : file;
}

function penaltyProblems(form: RaceForm): Problem[] {
  const problems: Problem[] = [];
  if (!positiveSeconds(form.penaltyStandS))
    problems.push({ key: 'profiles.problem.penalty_stand' });
  const within = form.penaltyWithinLaps;
  if (within === null || !Number.isInteger(within) || within < 0) {
    problems.push({ key: 'profiles.problem.penalty_within' });
  }
  if (!positiveSeconds(form.penaltyReplacementS)) {
    problems.push({ key: 'profiles.problem.penalty_replacement' });
  }
  for (const named of form.penaltyCatalog) {
    if (!named.name.trim()) problems.push({ key: 'profiles.problem.penalty_name' });
    if (!penaltyAmountOk(named)) problems.push({ key: 'profiles.problem.penalty_amount' });
  }
  for (const [kind, amount] of [
    [form.penaltyFalseStart, form.penaltyFalseStartAmount],
    [form.penaltyChaos, form.penaltyChaosAmount],
  ] as const) {
    if (kind !== 'none' && !penaltyAmountOk({ kind, amount })) {
      problems.push({ key: 'profiles.problem.penalty_amount' });
    }
  }
  return problems;
}

function pitStopsForm(file: PitStopsFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return {};
  const max = file.max ?? null;
  const min = file.min ?? null;
  const maxPenalty = max?.then.kind === 'penalty' ? penaltyForm(max.then.penalty) : null;
  const minPenalty = min ? penaltyForm(min.penalty) : null;
  return {
    pitMinStandS: file.min_stand_s ?? 1,
    pitMaxOn: max !== null,
    pitMax: max?.stops ?? form.pitMax,
    pitMaxThen: maxPenalty?.kind ?? 'no_refuel',
    pitMaxAmount: maxPenalty?.amount ?? form.pitMaxAmount,
    pitMinOn: min !== null,
    pitMin: min?.stops ?? form.pitMin,
    pitMinPenalty: minPenalty?.kind ?? form.pitMinPenalty,
    pitMinAmount: minPenalty?.amount ?? form.pitMinAmount,
  };
}

/** The pit stops section, or `null` while everything is as by default. */
function pitStopsFile(form: RaceForm): PitStopsFile | null {
  const minStand = roundSeconds(form.pitMinStandS ?? 1);
  if (minStand === 1 && !form.pitMaxOn && !form.pitMinOn) return null;
  return {
    min_stand_s: minStand,
    ...(form.pitMaxOn
      ? {
          max: {
            stops: form.pitMax ?? 1,
            then:
              form.pitMaxThen === 'no_refuel'
                ? { kind: 'no_refuel' as const }
                : {
                    kind: 'penalty' as const,
                    penalty: penaltyFile({ kind: form.pitMaxThen, amount: form.pitMaxAmount }),
                  },
          },
        }
      : {}),
    ...(form.pitMinOn
      ? {
          min: {
            stops: form.pitMin ?? 1,
            penalty: penaltyFile({ kind: form.pitMinPenalty, amount: form.pitMinAmount }),
          },
        }
      : {}),
  };
}

function driverChangesForm(
  file: DriverChangesFile | null | undefined,
  form: RaceForm,
): Partial<RaceForm> {
  const plan = file?.plan ?? null;
  const procedure = file?.procedure ?? null;
  const rule = (
    limit: number | undefined,
    then: BreachFile | undefined,
    fallback: ChangeRuleForm,
  ): ChangeRuleForm => {
    if (limit === undefined || then === undefined) return { ...fallback, on: false };
    const penalty = then.kind === 'penalty' ? penaltyForm(then.penalty) : null;
    return {
      on: true,
      limit,
      then: penalty?.kind ?? 'warn',
      amount: penalty?.amount ?? fallback.amount,
    };
  };
  return {
    changePlanOn: plan !== null,
    changeEveryMin: plan ? minutes(plan.every_s) : form.changeEveryMin,
    changeWarnS: plan?.warn_s ?? form.changeWarnS,
    changeProcedure: procedure?.kind ?? 'on_track',
    changeOffS: procedure?.kind === 'power_off' ? procedure.off_s : form.changeOffS,
    changeMinChanges: rule(
      file?.min_changes?.changes,
      file?.min_changes?.then,
      form.changeMinChanges,
    ),
    changeMaxStint: rule(
      file?.max_stint ? minutes(file.max_stint.stint_s) : undefined,
      file?.max_stint?.then,
      form.changeMaxStint,
    ),
    changeMinShare: rule(file?.min_share?.percent, file?.min_share?.then, form.changeMinShare),
  };
}

function breachFile(rule: ChangeRuleForm): BreachFile {
  return rule.then === 'warn'
    ? { kind: 'warn' }
    : { kind: 'penalty', penalty: penaltyFile({ kind: rule.then, amount: rule.amount }) };
}

/** The driver changes section, or `null` while nothing is planned. */
function driverChangesFile(form: RaceForm): DriverChangesFile | null {
  const file: DriverChangesFile = {
    ...(form.changePlanOn
      ? {
          plan: {
            every_s: seconds(form.changeEveryMin ?? 0),
            warn_s: roundSeconds(form.changeWarnS ?? 0),
          },
        }
      : {}),
    ...(form.changeProcedure === 'pit' ? { procedure: { kind: 'pit' as const } } : {}),
    ...(form.changeProcedure === 'power_off'
      ? { procedure: { kind: 'power_off' as const, off_s: roundSeconds(form.changeOffS ?? 0) } }
      : {}),
    ...(form.changeMinChanges.on
      ? {
          min_changes: {
            changes: form.changeMinChanges.limit ?? 0,
            then: breachFile(form.changeMinChanges),
          },
        }
      : {}),
    ...(form.changeMaxStint.on
      ? {
          max_stint: {
            stint_s: seconds(form.changeMaxStint.limit ?? 0),
            then: breachFile(form.changeMaxStint),
          },
        }
      : {}),
    ...(form.changeMinShare.on
      ? {
          min_share: {
            percent: form.changeMinShare.limit ?? 0,
            then: breachFile(form.changeMinShare),
          },
        }
      : {}),
  };
  return Object.keys(file).length > 0 ? file : null;
}

function driverChangeProblems(form: RaceForm): Problem[] {
  const problems: Problem[] = [];
  const every = form.changeEveryMin;
  const warn = form.changeWarnS;
  if (
    form.changePlanOn &&
    (every === null ||
      !positiveSeconds(every * 60) ||
      warn === null ||
      warn < 0 ||
      warn >= every * 60)
  ) {
    problems.push({ key: 'profiles.problem.change_plan' });
  }
  const { changeMinChanges: changes, changeMaxStint: stint, changeMinShare: share } = form;
  const penaltyOk = (rule: ChangeRuleForm) =>
    rule.then === 'warn' || penaltyAmountOk({ kind: rule.then, amount: rule.amount });
  const broken =
    (form.changeProcedure === 'power_off' && !positiveSeconds(form.changeOffS)) ||
    (changes.on && (!wholeAtLeastOne(changes.limit) || !penaltyOk(changes))) ||
    (stint.on &&
      (stint.limit === null || !positiveSeconds(stint.limit * 60) || !penaltyOk(stint))) ||
    (share.on && (!wholeAtLeastOne(share.limit) || share.limit > 100 || !penaltyOk(share)));
  if (broken) problems.push({ key: 'profiles.problem.change_rules' });
  return problems;
}

function pitStopProblems(form: RaceForm): Problem[] {
  const problems: Problem[] = [];
  if (!positiveSeconds(form.pitMinStandS)) problems.push({ key: 'profiles.problem.pit_stand' });
  const counts = [...(form.pitMaxOn ? [form.pitMax] : []), ...(form.pitMinOn ? [form.pitMin] : [])];
  if (counts.some((count) => !wholeAtLeastOne(count))) {
    problems.push({ key: 'profiles.problem.pit_count' });
  }
  if (
    form.pitMaxOn &&
    form.pitMaxThen !== 'no_refuel' &&
    !penaltyAmountOk({ kind: form.pitMaxThen, amount: form.pitMaxAmount })
  ) {
    problems.push({ key: 'profiles.problem.penalty_amount' });
  }
  if (form.pitMinOn && !penaltyAmountOk({ kind: form.pitMinPenalty, amount: form.pitMinAmount })) {
    problems.push({ key: 'profiles.problem.penalty_amount' });
  }
  if (
    form.pitMaxOn &&
    form.pitMinOn &&
    wholeAtLeastOne(form.pitMax) &&
    wholeAtLeastOne(form.pitMin) &&
    (form.pitMin ?? 0) > (form.pitMax ?? 0)
  ) {
    problems.push({ key: 'profiles.problem.pit_min_above_max' });
  }
  return problems;
}

function startLightsProblems(form: RaceForm): Problem[] {
  const rollOut = form.lightsRollOutS;
  return form.startLights && (rollOut === null || !Number.isFinite(rollOut) || rollOut < 0)
    ? [{ key: 'profiles.problem.lights_roll_out' }]
    : [];
}

/** An occasion of the file: missing or `true` (as files said before
 * there were start modes) is the five-light start, `false` none. */
export function startModeChoice(occasion: boolean | StartMode | undefined): StartModeChoice {
  if (occasion === undefined || occasion === true) return 'f1';
  return occasion === false ? 'none' : occasion;
}

/** A file without the section has no start lights, though new profiles
 * have them. */
function startLightsForm(file: StartLightsFile | null | undefined): Partial<RaceForm> {
  if (!file) return { startLights: false };
  return {
    startLights: true,
    lightsRace: startModeChoice(file.race),
    lightsQualifying: startModeChoice(file.qualifying),
    lightsResume: startModeChoice(file.resume),
    lightsPower: file.power ?? true,
    lightsRollOutS: file.roll_out_s ?? 2,
    lightsFalseStart: file.false_start ?? 'abort',
  };
}

/** An occasion as the file has it: its start mode, or `false`. */
function occasionFile(choice: StartModeChoice): StartMode | false {
  return choice === 'none' ? false : choice;
}

function startLightsFile(form: RaceForm): StartLightsFile | null {
  if (!form.startLights) return null;
  return {
    race: occasionFile(form.lightsRace),
    qualifying: occasionFile(form.lightsQualifying),
    resume: occasionFile(form.lightsResume),
    power: form.lightsPower,
    roll_out_s: roundSeconds(form.lightsRollOutS ?? 0),
    false_start: form.lightsFalseStart,
  };
}

/** Sets the race format. A clock nobody chose follows it: in heats it stops
 * during pauses, since not everyone drives every heat and a pause would cost
 * only the drivers of its heat laps; in a single race it runs on. */
export function chooseMeeting(form: RaceForm, meeting: RaceForm['meeting']) {
  form.meeting = meeting;
  if (!form.raceClockChosen) form.raceClock = meeting === 'none' ? 'runs' : 'stops';
}

/** Sets the clock as the user wants it, whatever the race format. */
export function chooseRaceClock(form: RaceForm, clock: RaceClock) {
  form.raceClock = clock;
  form.raceClockChosen = true;
}

/** Whether pauses cost the drivers of a heat laps the others keep: a time
 * race in heats whose clock runs on. */
export function pausesCostLaps(form: RaceForm): boolean {
  return form.mode === 'time' && form.meeting !== 'none' && form.raceClock === 'runs';
}

/** The meeting fields of the form for `meeting`. */
function meetingForm(meeting: MeetingFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!meeting) return {};
  if (meeting.format === 'rotation') {
    return { meeting: 'rotation', meetingRotation: meeting.rotation };
  }
  if (meeting.format === 'bracket') return { meeting: 'bracket' };
  const finalists = meeting.finalists ?? null;
  return {
    meeting: 'heats_and_final',
    meetingSeeding: meeting.seeding,
    meetingHeatRotation: meeting.heat_rotation ?? 'none',
    meetingFinalistsLimited: finalists !== null,
    meetingFinalists: finalists ?? form.meetingFinalists,
    meetingFinalRotation: meeting.final_rotation ?? 'none',
  };
}

/** The meeting section for the form; `undefined` for none. */
function meetingFile(form: RaceForm): MeetingFile | undefined {
  switch (form.meeting) {
    case 'none':
      return undefined;
    case 'rotation':
      return { format: 'rotation', rotation: form.meetingRotation };
    case 'heats_and_final':
      return {
        format: 'heats_and_final',
        seeding: form.meetingSeeding,
        ...(form.meetingHeatRotation !== 'none' ? { heat_rotation: form.meetingHeatRotation } : {}),
        ...(form.meetingFinalistsLimited ? { finalists: form.meetingFinalists ?? 0 } : {}),
        ...(form.meetingFinalRotation !== 'none'
          ? { final_rotation: form.meetingFinalRotation }
          : {}),
      };
    case 'bracket':
      return { format: 'bracket' };
  }
}

/** The levels of a reminder field (fuel or tires): whole percents from 1
 * to 99, each once, separated by commas, semicolons or spaces (`%` signs
 * are allowed), in the order typed; nothing typed means no
 * reminders. `null` when the text is not such a list. */
export function remindersFromText(text: string): number[] | null {
  const levels: number[] = [];
  for (const part of text.replaceAll('%', ' ').split(/[\s,;]+/)) {
    if (part === '') continue;
    if (!/^\d+$/.test(part)) return null;
    const level = Number(part);
    if (level < 1 || level > 99 || levels.includes(level)) return null;
    levels.push(level);
  }
  return levels;
}

/** Reminder levels as their field shows them: `50, 25, 10`. */
export function remindersText(levels: readonly number[]): string {
  return levels.join(', ');
}

/** A reminder field's text once it is left: the levels highest first, as
 * they are saved; text that is no list stays as typed, to be fixed. */
export function tidyReminders(text: string): string {
  const levels = remindersFromText(text);
  return levels === null ? text : remindersText(levels.sort((a, b) => b - a));
}

/** The reminders a file gets, highest first; none while the text is no
 * list (such a form is not saved). */
function remindersFile(text: string): number[] {
  return (remindersFromText(text) ?? []).sort((a, b) => b - a);
}

function fuelForm(file: FuelFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return { fuel: false };
  const refuel = file.refuel;
  const empty = file.empty_tank;
  return {
    fuel: true,
    fuelConsumption: file.consumption_per_lap,
    fuelLow: file.low_level ?? form.fuelLow,
    fuelReminders: file.reminders ? remindersText(file.reminders) : form.fuelReminders,
    fuelRefuel: refuel?.mode ?? form.fuelRefuel,
    fuelRate: refuel?.mode === 'rate' ? refuel.per_second : form.fuelRate,
    fuelAmount: refuel?.mode === 'amount' ? refuel.amount : form.fuelAmount,
    fuelDelayS: file.delay_s ?? form.fuelDelayS,
    fuelEmpty: empty?.mode ?? form.fuelEmpty,
    fuelPenaltyS: empty?.mode === 'penalty' ? empty.penalty_s : form.fuelPenaltyS,
    fuelCarried: file.carry_between_heats ?? form.fuelCarried,
  };
}

function fuelFile(form: RaceForm): FuelFile | null {
  if (!form.fuel) return null;
  const refuel: RefuelFile =
    form.fuelRefuel === 'rate'
      ? { mode: 'rate', per_second: form.fuelRate ?? 0 }
      : form.fuelRefuel === 'amount'
        ? { mode: 'amount', amount: form.fuelAmount ?? 0 }
        : { mode: 'full' };
  return {
    consumption_per_lap: form.fuelConsumption ?? 0,
    low_level: form.fuelLow ?? 0,
    reminders: remindersFile(form.fuelReminders),
    refuel,
    delay_s: roundSeconds(form.fuelDelayS ?? 0),
    empty_tank:
      form.fuelEmpty === 'penalty'
        ? { mode: 'penalty', penalty_s: roundSeconds(form.fuelPenaltyS ?? 0) }
        : { mode: 'laps_do_not_count' },
    carry_between_heats: form.fuelCarried,
  };
}

const percent = (value: NumberField, zero = false): boolean =>
  value !== null && Number.isFinite(value) && (zero ? value >= 0 : value > 0) && value <= 100;

function fuelProblems(form: RaceForm): Problem[] {
  if (!form.fuel) return [];
  const problems: Problem[] = [];
  if (!percent(form.fuelConsumption)) problems.push({ key: 'profiles.problem.fuel_consumption' });
  if (!percent(form.fuelLow, true)) problems.push({ key: 'profiles.problem.fuel_low' });
  if (remindersFromText(form.fuelReminders) === null) {
    problems.push({ key: 'profiles.problem.fuel_reminders' });
  }
  const rate = form.fuelRate;
  const refuelOk =
    form.fuelRefuel === 'rate'
      ? rate !== null && Number.isFinite(rate) && rate > 0
      : form.fuelRefuel === 'amount'
        ? percent(form.fuelAmount)
        : true;
  if (!refuelOk) problems.push({ key: 'profiles.problem.fuel_refuel' });
  const delay = form.fuelDelayS;
  if (delay === null || !Number.isFinite(delay) || delay < 0) {
    problems.push({ key: 'profiles.problem.fuel_delay' });
  }
  if (form.fuelEmpty === 'penalty' && !positiveSeconds(form.fuelPenaltyS)) {
    problems.push({ key: 'profiles.problem.fuel_penalty' });
  }
  return problems;
}

function tiresForm(file: TiresFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return { tires: false };
  const worn = file.worn;
  return {
    tires: true,
    tireWear: file.wear_per_lap ?? form.tireWear,
    tireWornLevel: file.worn_level ?? form.tireWornLevel,
    tireReminders: file.reminders ? remindersText(file.reminders) : form.tireReminders,
    tireChangeS: file.change_s ?? form.tireChangeS,
    tireWorn: worn?.mode ?? form.tireWorn,
    tirePenaltyS: worn?.mode === 'penalty' ? worn.penalty_s : form.tirePenaltyS,
    tireRisingAtLevelS: worn?.mode === 'rising_penalty' ? worn.at_level_s : form.tireRisingAtLevelS,
    tireRisingAtZeroS: worn?.mode === 'rising_penalty' ? worn.at_zero_s : form.tireRisingAtZeroS,
    tireWrongTypeS: file.wrong_type_penalty_s ?? form.tireWrongTypeS,
    tireRainDryFactor: file.rain_tires_dry_factor ?? form.tireRainDryFactor,
    tireCarried: file.carry_between_heats ?? form.tireCarried,
  };
}

function tiresFile(form: RaceForm): TiresFile | null {
  if (!form.tires) return null;
  const worn: WornFile =
    form.tireWorn === 'penalty'
      ? { mode: 'penalty', penalty_s: roundSeconds(form.tirePenaltyS ?? 0) }
      : form.tireWorn === 'rising_penalty'
        ? {
            mode: 'rising_penalty',
            at_level_s: roundSeconds(form.tireRisingAtLevelS ?? 0),
            at_zero_s: roundSeconds(form.tireRisingAtZeroS ?? 0),
          }
        : { mode: 'laps_do_not_count' };
  return {
    wear_per_lap: form.tireWear ?? 0,
    worn_level: form.tireWornLevel ?? 0,
    reminders: remindersFile(form.tireReminders),
    change_s: roundSeconds(form.tireChangeS ?? 0),
    worn,
    wrong_type_penalty_s: roundSeconds(form.tireWrongTypeS ?? 0),
    rain_tires_dry_factor: form.tireRainDryFactor ?? 1,
    carry_between_heats: form.tireCarried,
  };
}

function drivingStyleForm(
  file: DrivingStyleFile | null | undefined,
  form: RaceForm,
): Partial<RaceForm> {
  if (!file) return { styleFuel: false, styleTires: false };
  return {
    styleFuel: file.fuel ?? true,
    styleTires: file.tires ?? true,
    styleReference: file.reference ?? form.styleReference,
    styleFastFactor: file.fast_factor ?? form.styleFastFactor,
    styleSlowFactor: file.slow_factor ?? form.styleSlowFactor,
    styleSlowPercent: file.slow_percent ?? form.styleSlowPercent,
  };
}

/** Whether fuel or tires follow the driving style, so the section is
 * written. */
const styleOn = (form: RaceForm): boolean => form.styleFuel || form.styleTires;

function drivingStyleFile(form: RaceForm): DrivingStyleFile | null {
  if (!styleOn(form)) return null;
  return {
    fuel: form.styleFuel,
    tires: form.styleTires,
    reference: form.styleReference,
    fast_factor: form.styleFastFactor ?? 0,
    slow_factor: form.styleSlowFactor ?? 0,
    slow_percent: form.styleSlowPercent ?? 0,
  };
}

/** A row of the editor's table of fuel and tires, a column each. */
export type FuelTireRow =
  'consumption' | 'reminders' | 'level' | 'pit' | 'consequence' | 'carried' | 'style';

/** The rows of the fuel and tires table: only the first (saying both are
 * off) while neither is on; what drivers take to their next heat only in
 * races in heats. A column that is off leaves its cells below the first
 * empty. */
export function fuelTireRows(form: RaceForm): FuelTireRow[] {
  if (!form.fuel && !form.tires) return ['consumption'];
  return [
    'consumption',
    'reminders',
    'level',
    'pit',
    'consequence',
    ...(form.meeting !== 'none' ? (['carried'] as const) : []),
    'style',
  ];
}

/** Whether the editor shows the fields of the driving style: when fuel or
 * tires that are on follow it, or while they have a problem (which keeps
 * the form from being saved, so it must stay in reach). */
export function styleShown(form: RaceForm): boolean {
  return (
    (form.fuel && form.styleFuel) ||
    (form.tires && form.styleTires) ||
    drivingStyleProblems(form).length > 0
  );
}

function drivingStyleProblems(form: RaceForm): Problem[] {
  if (!styleOn(form)) return [];
  const problems: Problem[] = [];
  const factor = (value: NumberField) =>
    value !== null && Number.isFinite(value) && value > 0 && value <= MAX_STYLE_FACTOR;
  if (!factor(form.styleFastFactor) || !factor(form.styleSlowFactor)) {
    problems.push({ key: 'profiles.problem.style_factor', params: { max: MAX_STYLE_FACTOR } });
  }
  if (!percent(form.styleSlowPercent)) {
    problems.push({ key: 'profiles.problem.style_slow_percent' });
  }
  return problems;
}

function rainForm(file: RainFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return { rain: false };
  // A missing `random` means the defaults, `null` none.
  const random = file.random === undefined ? {} : file.random;
  return {
    rain: true,
    rainRandom: random !== null,
    rainEveryMin: random?.every_s != null ? minutes(random.every_s) : form.rainEveryMin,
    rainChance: random?.chance ?? form.rainChance,
    rainShortestMin: random?.shortest_s != null ? minutes(random.shortest_s) : form.rainShortestMin,
    rainLongestMin: random?.longest_s != null ? minutes(random.longest_s) : form.rainLongestMin,
    rainWarningS: file.warning_s ?? form.rainWarningS,
  };
}

function rainFile(form: RaceForm): RainFile | null {
  if (!form.rain) return null;
  return {
    random: form.rainRandom
      ? {
          every_s: seconds(form.rainEveryMin ?? 0),
          chance: form.rainChance ?? 0,
          shortest_s: seconds(form.rainShortestMin ?? 0),
          longest_s: seconds(form.rainLongestMin ?? 0),
        }
      : null,
    warning_s: roundSeconds(form.rainWarningS ?? 0),
  };
}

const zeroOrMoreSeconds = (value: NumberField): boolean =>
  value !== null && Number.isFinite(value) && value >= 0;

function tireProblems(form: RaceForm): Problem[] {
  if (!form.tires) return [];
  const problems: Problem[] = [];
  if (!percent(form.tireWear)) problems.push({ key: 'profiles.problem.tire_wear' });
  if (!percent(form.tireWornLevel, true))
    problems.push({ key: 'profiles.problem.tire_worn_level' });
  if (remindersFromText(form.tireReminders) === null) {
    problems.push({ key: 'profiles.problem.tire_reminders' });
  }
  if (!positiveSeconds(form.tireChangeS)) problems.push({ key: 'profiles.problem.tire_change' });
  const wornOk =
    form.tireWorn === 'penalty'
      ? positiveSeconds(form.tirePenaltyS)
      : form.tireWorn === 'rising_penalty'
        ? zeroOrMoreSeconds(form.tireRisingAtLevelS) && zeroOrMoreSeconds(form.tireRisingAtZeroS)
        : true;
  if (!wornOk) problems.push({ key: 'profiles.problem.tire_penalty' });
  problems.push(...rainTireProblems(form));
  return problems;
}

/** The problems of the tire fields about rain (in the rain tab). */
function rainTireProblems(form: RaceForm): Problem[] {
  if (!form.tires) return [];
  const problems: Problem[] = [];
  if (!zeroOrMoreSeconds(form.tireWrongTypeS)) {
    problems.push({ key: 'profiles.problem.tire_wrong_type' });
  }
  const factor = form.tireRainDryFactor;
  if (factor === null || !Number.isFinite(factor) || factor < 1 || factor > 10) {
    problems.push({ key: 'profiles.problem.tire_factor' });
  }
  return problems;
}

/** Whether the rain tab shows the tire fields about rain (the penalty on
 * the wrong tires, the wear of rain tires on a dry track): while tires
 * and rain are on, or while those fields have a problem (which keeps the
 * form from being saved, so it must stay in reach). They are part of the
 * tires section all the same. */
export function rainTiresShown(form: RaceForm): boolean {
  return form.tires && (form.rain || rainTireProblems(form).length > 0);
}

function rainProblems(form: RaceForm): Problem[] {
  if (!form.rain) return [];
  const problems: Problem[] = [];
  if (form.rainRandom) {
    const every = form.rainEveryMin;
    if (every === null || !positiveSeconds(every * 60)) {
      problems.push({ key: 'profiles.problem.rain_every' });
    }
    if (!percent(form.rainChance, true)) problems.push({ key: 'profiles.problem.rain_chance' });
    const shortest = form.rainShortestMin;
    const longest = form.rainLongestMin;
    if (
      shortest === null ||
      longest === null ||
      !positiveSeconds(shortest * 60) ||
      !positiveSeconds(longest * 60) ||
      longest < shortest
    ) {
      problems.push({ key: 'profiles.problem.rain_length' });
    }
  }
  if (!zeroOrMoreSeconds(form.rainWarningS))
    problems.push({ key: 'profiles.problem.rain_warning' });
  return problems;
}

export function raceFormFrom(file: RaceFile): RaceForm {
  const form = newRaceForm();
  const limit = file.practice?.time_limit_s;
  const length = file.qualifying?.length;
  const lane = file.qualifying?.lane;
  const laneOff = file.lane_off_at_finish;
  return {
    ...form,
    name: file.name,
    scale: file.scale ?? null,
    mode: file.mode.kind,
    laps: file.mode.kind === 'laps' ? file.mode.laps : form.laps,
    durationMin: file.mode.kind === 'time' ? minutes(file.mode.duration_s) : form.durationMin,
    finish: file.finish,
    ranking: file.ranking ?? 'distance',
    laneOffOn: laneOff != null,
    laneOffDelayS: laneOff?.delay_s ?? LANE_OFF_DELAY_S,
    bounceNotice: file.sensor_bounce_notice ?? true,
    runningLap: file.pause.running_lap,
    raceClock: file.pause.race_clock,
    raceClockChosen: true,
    practiceRanking: file.practice?.ranking ?? form.practiceRanking,
    practiceLimited: limit != null,
    practiceLimitMin: limit != null ? minutes(limit) : form.practiceLimitMin,
    qualifyingMode: length?.kind ?? form.qualifyingMode,
    qualifyingLaps: length?.kind === 'laps' ? length.laps : form.qualifyingLaps,
    qualifyingDurationMin:
      length?.kind === 'time' ? minutes(length.duration_s) : form.qualifyingDurationMin,
    qualifyingFormat: file.qualifying?.format ?? form.qualifyingFormat,
    qualifyingLane: lane ?? form.qualifyingLane,
    ...meetingForm(file.meeting, form),
    ...fuelForm(file.fuel, form),
    ...tiresForm(file.tires, form),
    ...drivingStyleForm(file.driving_style, form),
    ...rainForm(file.rain, form),
    ...knockoutForm(file.knockout, form),
    ...pursuitForm(file.pursuit),
    ...startLightsForm(file.start_lights),
    ...penaltiesForm(file.penalties, form),
    ...pitStopsForm(file.pit_stops, form),
    ...driverChangesForm(file.driver_changes, form),
  };
}

function length(mode: 'laps' | 'time', laps: NumberField, durationMin: NumberField): LengthFile {
  return mode === 'laps'
    ? { kind: 'laps', laps: laps ?? 0 }
    : { kind: 'time', duration_s: seconds(durationMin ?? 0) };
}

/** The race's length. A knock-out race has none of its own and hides the
 * field, yet the file needs one the service takes: one left empty is
 * written as a new race's. */
function raceLength(form: RaceForm): LengthFile {
  if (knockoutRace(form) && lengthProblem(form.mode, form.laps, form.durationMin)) {
    return length(form.mode, RACE_LAPS, RACE_MIN);
  }
  return length(form.mode, form.laps, form.durationMin);
}

/** The file for a form without problems, with practice and qualifying
 * written out in full. */
export function raceFileFrom(form: RaceForm): RaceFile {
  const oneAtATime = form.qualifyingFormat === 'one_at_a_time';
  const meeting = meetingFile(form);
  const fuel = fuelFile(form);
  const tires = tiresFile(form);
  const rain = rainFile(form);
  const driving_style = drivingStyleFile(form);
  const start_lights = startLightsFile(form);
  const penalties = penaltiesFile(form);
  const pit_stops = pitStopsFile(form);
  const driver_changes = driverChangesFile(form);
  const knockout = knockoutFile(form);
  const pursuit = pursuitFile(form);
  return {
    format: 'slotpilot.race',
    version: 1,
    name: form.name.trim(),
    mode: raceLength(form),
    finish: form.finish,
    // A knock-out race places by going out and a bracket by its duels, so
    // both by distance in their file.
    ...(form.ranking === 'consistency' && !placesByDistance(form) ? { ranking: form.ranking } : {}),
    ...(knockout ? { knockout } : {}),
    ...(pursuit ? { pursuit } : {}),
    ...(form.laneOffOn
      ? { lane_off_at_finish: { delay_s: roundSeconds(form.laneOffDelayS ?? 0) } }
      : {}),
    ...(form.bounceNotice ? {} : { sensor_bounce_notice: false }),
    pause: { running_lap: form.runningLap, race_clock: form.raceClock },
    practice: {
      ranking: form.practiceRanking,
      ...(form.practiceLimited ? { time_limit_s: seconds(form.practiceLimitMin ?? 0) } : {}),
    },
    qualifying: {
      length: length(form.qualifyingMode, form.qualifyingLaps, form.qualifyingDurationMin),
      format: form.qualifyingFormat,
      ...(oneAtATime ? { lane: form.qualifyingLane ?? 0 } : {}),
    },
    ...(meeting ? { meeting } : {}),
    ...(fuel ? { fuel } : {}),
    ...(tires ? { tires } : {}),
    ...(rain ? { rain } : {}),
    ...(driving_style ? { driving_style } : {}),
    ...(start_lights ? { start_lights } : {}),
    ...(penalties ? { penalties } : {}),
    ...(form.scale === null ? {} : { scale: form.scale }),
    ...(pit_stops ? { pit_stops } : {}),
    ...(driver_changes ? { driver_changes } : {}),
  };
}

function lengthProblem(mode: 'laps' | 'time', laps: NumberField, durationMin: NumberField) {
  return mode === 'laps'
    ? !wholeAtLeastOne(laps)
    : durationMin === null || !positiveSeconds(durationMin * 60);
}

export function raceProblems(form: RaceForm): Problem[] {
  const problems: Problem[] = [];
  if (!form.name.trim()) problems.push({ key: 'profiles.problem.name' });
  const scale = scaleProblem(form.scale);
  if (scale) problems.push(scale);
  // A knock-out race has no length of its own.
  if (!knockoutRace(form) && lengthProblem(form.mode, form.laps, form.durationMin)) {
    problems.push({
      key: form.mode === 'laps' ? 'profiles.problem.laps' : 'profiles.problem.duration',
    });
  }
  const delay = form.laneOffDelayS;
  if (form.laneOffOn && !(delay !== null && delay >= 0 && delay <= LANE_OFF_DELAY_MAX_S)) {
    problems.push({
      key: 'profiles.problem.lane_off_delay',
      params: { max: LANE_OFF_DELAY_MAX_S },
    });
  }
  const limit = form.practiceLimitMin;
  if (form.practiceLimited && (limit === null || !positiveSeconds(limit * 60))) {
    problems.push({ key: 'profiles.problem.practice_limit' });
  }
  if (lengthProblem(form.qualifyingMode, form.qualifyingLaps, form.qualifyingDurationMin)) {
    problems.push({ key: 'profiles.problem.qualifying_length' });
  }
  const lane = form.qualifyingLane;
  if (form.qualifyingFormat === 'one_at_a_time' && !(wholeAtLeastOne(lane) && lane <= MAX_LANES)) {
    problems.push({ key: 'profiles.problem.qualifying_lane', params: { max: MAX_LANES } });
  }
  const finalists = form.meetingFinalists;
  if (
    form.meeting === 'heats_and_final' &&
    form.meetingFinalistsLimited &&
    !(wholeAtLeastOne(finalists) && finalists <= MAX_LANES)
  ) {
    problems.push({ key: 'profiles.problem.finalists', params: { max: MAX_LANES } });
  }
  return [
    ...problems,
    ...fuelProblems(form),
    ...tireProblems(form),
    ...drivingStyleProblems(form),
    ...rainProblems(form),
    ...knockoutProblems(form),
    ...pursuitProblems(form),
    ...startLightsProblems(form),
    ...penaltyProblems(form),
    ...pitStopProblems(form),
    ...driverChangeProblems(form),
  ];
}

/** The tabs of the track profile form; chaos buttons without a lane and
 * start lights only where a device has inputs and outputs to wire, start
 * lights also with an LED light. */
export type TrackTab = 'general' | 'devices' | 'lanes' | 'chaos' | 'lights';

export function trackTabs(form: Pick<TrackForm, 'devices'>): TrackTab[] {
  const wired = hasWiredDevice(form);
  return [
    'general',
    'devices',
    'lanes',
    ...(wired ? (['chaos'] as const) : []),
    ...(wired || form.devices.some((device) => device.kind === 'adalight')
      ? (['lights'] as const)
      : []),
  ];
}

/** Whether a device of the track has pins to wire: any but the
 * simulator, which plays its sensors, buttons and lamps itself, and an LED
 * light, which has none. */
export function hasWiredDevice(form: Pick<TrackForm, 'devices'>): boolean {
  return form.devices.some((device) => device.kind !== 'simulator' && device.kind !== 'adalight');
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

/** The tabs of the race profile form: general (name, scale), the race
 * with its pause, practice and qualifying, races in heats, fuel with pit
 * stops, tires and driving style, rain, start lights, penalties and driver
 * changes. */
export const RACE_TABS = [
  'general',
  'race',
  'practice',
  'meeting',
  'fuel',
  'rain',
  'lights',
  'penalties',
  'changes',
] as const;
export type RaceTab = (typeof RACE_TABS)[number];
