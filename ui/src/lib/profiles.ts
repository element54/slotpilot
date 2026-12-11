// Track and race profiles: their files, as schemas/ in the repository
// describes them and crates/slotpilot-store/src/profile.rs reads them, and
// the forms that edit them. Files hold times in seconds; the forms show
// lap times in seconds and durations in minutes.

import type { MessageKey, Params } from './i18n';
import { tcpTarget, validHost, validTcpPort, validUid } from './osrp';
import { MAX_SCALE, validScale } from './scale';

export const MAX_LANES = 8;

export type Grid = 'before_line' | 'past_line';

/** The highest input and output numbers a track profile may name. */
export const MAX_INPUT = 128;
export const MAX_OUTPUT = 128;
/** The Legacy Arduino Due has no input above 64. */
export const LEGACY_MAX_INPUT = 64;
/** The legacy controllers have no output above 16. */
export const LEGACY_MAX_OUTPUT = 16;
/** No USB box has more than 16 inputs or outputs. */
export const USB_BOX_MAX_PIN = 16;
export const MAX_BOX_NUMBER = 255;

/** The highest input and output numbers the controller may have. */
export function pinLimits(controller: ControllerFile['kind']): { input: number; output: number } {
  switch (controller) {
    case 'legacy_usb_box':
      return { input: USB_BOX_MAX_PIN, output: USB_BOX_MAX_PIN };
    case 'legacy_arduino_due':
      return { input: LEGACY_MAX_INPUT, output: LEGACY_MAX_OUTPUT };
    default:
      return { input: MAX_INPUT, output: MAX_OUTPUT };
  }
}

export type Level = 'low' | 'high';

/** A controller input and the level at which it counts as active. */
export interface InputFile {
  input: number;
  active: Level;
}

/** A chaos input: a button pressed to pause, or a switch that pauses
 * while it is on and resumes when switched off. */
export interface ChaosInputFile extends InputFile {
  /** Missing: a button. */
  kind?: 'button' | 'switch';
}

/** A controller output and the level that switches its load on. */
export interface OutputFile {
  output: number;
  on: Level;
}

export interface LaneFile {
  /** Missing: the lane is shown by its number. */
  name?: string | null;
  /** `#rrggbb` */
  color: string;
  min_lap_s: number;
  /** The length of one lap in whole centimetres; missing: unknown. */
  length_cm?: number;
  /** The start/finish sensor; needed by the legacy controller. */
  sensor?: InputFile;
  /** The relay that switches the lane's track power. */
  power?: OutputFile;
  chaos_button?: ChaosInputFile;
  /** Where the car refuels; missing: at start/finish. */
  refuel?: LaneRefuelFile;
  /** The timing points between start/finish and start/finish, in the
   * direction of travel; timing point n ends sector n. Missing: none. */
  timing_points?: TimingPointFile[];
  /** How the lane's top speed is measured; missing: it is not. */
  speed_trap?: SpeedTrapFile;
}

/** A timing point; its sensor is needed by the legacy controller. */
export interface TimingPointFile {
  sensor?: InputFile;
}

/** A speed trap: two sensors of its own `distance_cm` apart (needed by the
 * legacy controller), or one of the lane's sectors, `length_cm` long. */
export type SpeedTrapFile =
  | { kind: 'sensors'; entry?: InputFile; exit?: InputFile; distance_cm: number }
  | { kind: 'sector'; sector: number; length_cm: number };

/** The most timing points a lane may have, as the service allows. */
export const MAX_TIMING_POINTS = 8;

/** Where a lane's car refuels: over the start/finish sensor, over a refuel
 * sensor of its own, in a refuel zone between an entry and an exit sensor,
 * or nowhere. The inputs are needed by the legacy controller. */
export type LaneRefuelFile =
  | { kind: 'start_finish' }
  | { kind: 'sensor'; sensor?: InputFile }
  | { kind: 'zone'; entry?: InputFile; exit?: InputFile }
  | { kind: 'none' };

export type RefuelKind = LaneRefuelFile['kind'];

/** The kinds of refuel point, in the order the form offers them. */
export const REFUEL_KINDS: readonly RefuelKind[] = ['start_finish', 'sensor', 'zone', 'none'];

/** Missing: the simulator, as an analog track. */
export type ControllerFile =
  /** `halts`: it stops all cars at once, as a digital system does,
   * instead of switching a relay per lane; missing: false. */
  | { kind: 'simulator'; halts?: boolean; own_start_lights?: boolean }
  | { kind: 'legacy_arduino_due'; port: string }
  /** `box` missing: the only USB box plugged in. */
  | { kind: 'legacy_usb_box'; box?: number }
  /** A device that speaks OSRP; inputs and outputs are its pin numbers.
   * `watchdog_s`: how long it waits without a word before it cuts the
   * power, 0.5–60 s; missing: 2. */
  | { kind: 'osrp_serial'; port: string; watchdog_s?: number }
  /** The same over TCP: at `host` (and `port`, default 7350), or found on
   * the network by its `uid`. */
  | { kind: 'osrp_tcp'; host: string; port?: number; watchdog_s?: number }
  | { kind: 'osrp_tcp'; uid: string; watchdog_s?: number };

/** An OSRP device's watchdog time unless the track profile says
 * otherwise, and the range it may have, in seconds. */
export const OSRP_WATCHDOG_S = 2;
export const OSRP_WATCHDOG_MIN_S = 0.5;
export const OSRP_WATCHDOG_MAX_S = 60;

export interface TrackFile {
  format: 'slotpilot.track';
  version: 1;
  name: string;
  grid: Grid;
  lanes: LaneFile[];
  controller?: ControllerFile;
  /** Chaos buttons that belong to no lane, e.g. a marshal's. */
  chaos_buttons?: ChaosInputFile[];
  /** Start lights on the controller's outputs; missing: on screen only. */
  start_lights?: StartLightsWiringFile;
}

/** The most red lights start lights have. */
export const RED_LIGHTS = 5;

/** Start lights wired to the controller; each lamp optional, at least one
 * needed. */
export interface StartLightsWiringFile {
  /** In the order they come on; at most five. */
  red?: OutputFile[];
  green?: OutputFile;
  yellow?: OutputFile;
  /** Missing: yellow flashes. */
  yellow_blinks?: boolean;
}

export type LengthFile = { kind: 'laps'; laps: number } | { kind: 'time'; duration_s: number };

export type Finish = 'each_driver' | 'after_leader';
export type RunningLap = 'continue' | 'restart';
export type RaceClock = 'runs' | 'stops';
export type PracticeRanking = 'best_lap' | 'laps';
export type QualifyingFormat = 'simultaneous' | 'one_at_a_time';
export type Rotation = 'sequential' | 'alternating';
export type Seeding = 'consecutive' | 'spread';

/** A race with more drivers than lanes, driven in heats. */
export type MeetingFile =
  | { format: 'rotation'; rotation: Rotation }
  | {
      format: 'heats_and_final';
      seeding: Seeding;
      heat_rotation?: Rotation | null;
      /** Missing: one finalist per lane. */
      finalists?: number | null;
      final_rotation?: Rotation | null;
    };

export interface RaceFile {
  format: 'slotpilot.race';
  version: 1;
  name: string;
  mode: LengthFile;
  finish: Finish;
  pause: { running_lap: RunningLap; race_clock: RaceClock };
  practice?: { ranking?: PracticeRanking; time_limit_s?: number | null };
  qualifying?: {
    length?: LengthFile;
    format?: QualifyingFormat;
    /** One at a time: the lane, counting from 1. */
    lane?: number | null;
  };
  /** Missing or `null`: one driver per lane. */
  meeting?: MeetingFile | null;
  /** Missing or `null`: races without fuel. */
  fuel?: FuelFile | null;
  /** Missing or `null`: no start lights, every start is at once. */
  start_lights?: StartLightsFile | null;
  /** Missing or `null`: no catalog, none given automatically, and a
   * stop-and-go as by default. */
  penalties?: PenaltiesFile | null;
  /** The scale of every car as the denominator of 1:n; missing or `null`:
   * each car's own. */
  scale?: number | null;
  /** Missing or `null`: stops count from 1 s on, without limits. */
  pit_stops?: PitStopsFile | null;
  /** Missing or `null`: no driver changes planned. */
  driver_changes?: DriverChangesFile | null;
}

/** How the drivers of a team take turns. */
export interface DriverChangesFile {
  /** A change every `every_s` on the race clock, warned `warn_s` before
   * (missing: 60, 0: not); missing or `null`: none planned. */
  plan?: { every_s: number; warn_s?: number } | null;
  /** What happens on the track at a change; missing: `on_track`. */
  procedure?: { kind: 'on_track' | 'pit' } | { kind: 'power_off'; off_s: number } | null;
  min_changes?: { changes: number; then: BreachFile } | null;
  max_stint?: { stint_s: number; then: BreachFile } | null;
  min_share?: { percent: number; then: BreachFile } | null;
}

/** What breaking a rule of driver changes brings. */
export type BreachFile = { kind: 'warn' } | { kind: 'penalty'; penalty: PenaltyFile };

/** A rule of driver changes in the form: on, its limit, and what breaking
 * it brings (`warn` or a penalty with its amount). */
export interface ChangeRuleForm {
  on: boolean;
  limit: NumberField;
  then: 'warn' | PenaltyFile['kind'];
  amount: NumberField;
}

/** Pit stops: which count, and the limits of a race. */
export interface PitStopsFile {
  /** Shorter stops do not count; missing: 1. */
  min_stand_s?: number;
  /** The most stops allowed, and what any beyond bring. */
  max?: {
    stops: number;
    then: { kind: 'no_refuel' } | { kind: 'penalty'; penalty: PenaltyFile };
  } | null;
  /** The stops required; the penalty for each one missing. */
  min?: { stops: number; penalty: PenaltyFile } | null;
}

/** A penalty in a race profile; times in seconds. */
export type PenaltyFile =
  | { kind: 'time'; time_s: number }
  | { kind: 'laps'; laps: number }
  | { kind: 'stop_and_go' }
  | { kind: 'disqualified' };

export interface PenaltiesFile {
  /** How a stop-and-go is served; missing fields as by default. */
  stop_and_go?: { stand_s?: number; within_laps?: number; replacement_s?: number };
  /** Named penalties race control picks from. */
  catalog?: { name: string; penalty: PenaltyFile }[];
  /** Given for a false start; missing or `null`: none. */
  false_start?: PenaltyFile | null;
  /** Given for pressing the lane's chaos button; missing or `null`: none. */
  chaos?: PenaltyFile | null;
}

/** A penalty in the form: its kind and amount (seconds or laps). */
export interface PenaltyForm {
  kind: PenaltyFile['kind'];
  amount: NumberField;
}

/** When the start lights count down; missing fields are on, a false start
 * aborts the countdown. */
export interface StartLightsFile {
  race?: boolean;
  qualifying?: boolean;
  resume?: boolean;
  false_start?: FalseStart;
}

/** What a car passing start/finish while the lights are red means. */
export type FalseStart = 'abort' | 'report';

/** Fuel for races; amounts in percent of a full tank. */
export interface FuelFile {
  consumption_per_lap: number;
  low_level?: number;
  refuel?: RefuelFile;
  delay_s?: number;
  empty_tank?: EmptyTankFile;
}

export type RefuelFile =
  { mode: 'rate'; per_second: number } | { mode: 'amount'; amount: number } | { mode: 'full' };

export type EmptyTankFile = { mode: 'laps_do_not_count' } | { mode: 'penalty'; penalty_s: number };

/** A profile as the service lists it: its id and its file. */
export interface Profile<File> {
  id: string;
  profile: File;
}

/** A form field holding a number; `null` while empty. */
type NumberField = number | null;

/** An input or output as the form edits it; `number` is `null` while
 * nothing is wired. */
export interface PinForm {
  number: NumberField;
  level: Level;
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
export type SpeedTrapKind = 'none' | SpeedTrapFile['kind'];

/** The kinds of speed trap, in the order the form offers them. */
export const SPEED_TRAP_KINDS: readonly SpeedTrapKind[] = ['none', 'sensors', 'sector'];

export interface TrackForm {
  name: string;
  grid: Grid;
  lanes: LaneForm[];
  controller: ControllerFile['kind'];
  /** The legacy controller's serial port; kept while another controller
   * is chosen. */
  port: string;
  /** The USB box's box number; `null` for the only box plugged in. Kept
   * while another controller is chosen. */
  boxNumber: NumberField;
  /** How an OSRP device on the network is found: at an address or by its
   * uid. The fields below are kept while the other way is chosen. */
  tcpBy: 'address' | 'uid';
  host: string;
  /** `null`: the usual port. */
  tcpPort: NumberField;
  uid: string;
  /** An OSRP device's watchdog time in seconds; `null` for the usual.
   * Kept while another controller is chosen. */
  watchdogS: NumberField;
  /** Whether the simulator stops all cars at once, as a digital system,
   * instead of switching a relay per lane. */
  simHalts: boolean;
  /** Whether the simulator runs start lights of its own instead of the
   * service timing them. */
  simOwnLights: boolean;
  /** Chaos buttons without a lane; empty ones are left out. */
  chaosButtons: ChaosForm[];
  startLights: TrackLightsForm;
}

/** Start lights on the controller as the form edits them: five red slots
 * whose empty ones are left out, green and yellow. */
export interface TrackLightsForm {
  red: PinForm[];
  green: PinForm;
  yellow: PinForm;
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
  runningLap: RunningLap;
  raceClock: RaceClock;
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
  /** Races with fuel. */
  fuel: boolean;
  /** Percent of a full tank per lap. */
  fuelConsumption: NumberField;
  /** Percent at which the tank counts as low. */
  fuelLow: NumberField;
  fuelRefuel: RefuelFile['mode'];
  /** Percent per second. */
  fuelRate: NumberField;
  /** Percent per stop. */
  fuelAmount: NumberField;
  fuelDelayS: NumberField;
  fuelEmpty: EmptyTankFile['mode'];
  fuelPenaltyS: NumberField;
  /** Start lights in use. */
  startLights: boolean;
  lightsRace: boolean;
  lightsQualifying: boolean;
  lightsResume: boolean;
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

/** What is wrong with a form, as a text in the UI language. */
export interface Problem {
  key: MessageKey;
  params?: Params;
}

/** Lane colours offered for new lanes, one per lane. */
export const laneColors: readonly string[] = [
  '#3b82f6',
  '#ef4444',
  '#22c55e',
  '#eab308',
  '#a855f7',
  '#f97316',
  '#06b6d4',
  '#ec4899',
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

/** Nothing wired; sensors and buttons usually pull their input low. */
const unwired = (): PinForm => ({ number: null, level: 'low' });

const noChaos = (): ChaosForm => ({ ...unwired(), switch: false });

const chaosForm = (input?: ChaosInputFile): ChaosForm => ({
  ...inputForm(input),
  switch: input?.kind === 'switch',
});

const chaosFile = (form: ChaosForm): ChaosInputFile | undefined => {
  const input = inputFile(form);
  return input && form.switch ? { ...input, kind: 'switch' } : input;
};

const outputForm = (pin?: OutputFile): PinForm =>
  pin ? { number: pin.output, level: pin.on } : unwired();

function trackLightsForm(file?: StartLightsWiringFile): TrackLightsForm {
  const red = file?.red ?? [];
  return {
    red: Array.from({ length: RED_LIGHTS }, (_, index) => outputForm(red[index])),
    green: outputForm(file?.green),
    yellow: outputForm(file?.yellow),
    yellowBlinks: file?.yellow_blinks ?? true,
  };
}

function newLane(index: number): LaneForm {
  return {
    name: '',
    color: laneColors[index % laneColors.length],
    minLapS: DEFAULT_MIN_LAP_S,
    lengthCm: null,
    sensor: unwired(),
    power: unwired(),
    chaos: noChaos(),
    refuel: 'start_finish',
    refuelSensor: unwired(),
    refuelEntry: unwired(),
    refuelExit: unwired(),
    timingPoints: [],
    trap: 'none',
    trapEntry: unwired(),
    trapExit: unwired(),
    trapDistanceCm: null,
    trapSector: 1,
    trapLengthCm: null,
  };
}

export function newTrackForm(): TrackForm {
  return {
    name: '',
    grid: 'past_line',
    lanes: [newLane(0), newLane(1)],
    controller: 'simulator',
    port: '',
    boxNumber: null,
    tcpBy: 'uid',
    host: '',
    tcpPort: null,
    uid: '',
    watchdogS: null,
    simHalts: false,
    simOwnLights: false,
    chaosButtons: [],
    startLights: trackLightsForm(),
  };
}

const inputForm = (pin?: InputFile): PinForm =>
  pin ? { number: pin.input, level: pin.active } : unwired();

export function trackFormFrom(file: TrackFile): TrackForm {
  return {
    name: file.name,
    grid: file.grid,
    lanes: file.lanes.map((lane) => ({
      name: lane.name ?? '',
      color: lane.color,
      minLapS: lane.min_lap_s,
      lengthCm: lane.length_cm ?? null,
      sensor: inputForm(lane.sensor),
      power: outputForm(lane.power),
      chaos: chaosForm(lane.chaos_button),
      refuel: lane.refuel?.kind ?? 'start_finish',
      refuelSensor: inputForm(lane.refuel?.kind === 'sensor' ? lane.refuel.sensor : undefined),
      refuelEntry: inputForm(lane.refuel?.kind === 'zone' ? lane.refuel.entry : undefined),
      refuelExit: inputForm(lane.refuel?.kind === 'zone' ? lane.refuel.exit : undefined),
      ...timingForm(lane),
    })),
    controller: file.controller?.kind ?? 'simulator',
    port:
      file.controller?.kind === 'legacy_arduino_due' || file.controller?.kind === 'osrp_serial'
        ? file.controller.port
        : '',
    boxNumber: file.controller?.kind === 'legacy_usb_box' ? (file.controller.box ?? null) : null,
    ...tcpForm(file.controller),
    watchdogS:
      file.controller?.kind === 'osrp_serial' || file.controller?.kind === 'osrp_tcp'
        ? (file.controller.watchdog_s ?? null)
        : null,
    simHalts: file.controller?.kind === 'simulator' && file.controller.halts === true,
    simOwnLights:
      file.controller?.kind === 'simulator' && file.controller.own_start_lights === true,
    chaosButtons: (file.chaos_buttons ?? []).map(chaosForm),
    startLights: trackLightsForm(file.start_lights),
  };
}

/** The timing fields of a lane's form. */
function timingForm(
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
    timingPoints: (lane.timing_points ?? []).map((point) => inputForm(point.sensor)),
    trap: trap?.kind ?? 'none',
    trapEntry: inputForm(sensors?.entry),
    trapExit: inputForm(sensors?.exit),
    trapDistanceCm: sensors?.distance_cm ?? null,
    trapSector: sector?.sector ?? 1,
    trapLengthCm: sector?.length_cm ?? null,
  };
}

const inputFile = (pin: PinForm): InputFile | undefined =>
  pin.number === null ? undefined : { input: pin.number, active: pin.level };

const outputFile = (pin: PinForm): OutputFile | undefined =>
  pin.number === null ? undefined : { output: pin.number, on: pin.level };

/** The file for a form without problems. */
export function trackFileFrom(form: TrackForm): TrackFile {
  return {
    format: 'slotpilot.track',
    version: 1,
    name: form.name.trim(),
    grid: form.grid,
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
        ...timingFile(lane, form.controller === 'simulator'),
      };
    }),
    ...controllerFile(form),
    ...chaosButtonsFile(form.chaosButtons),
    ...trackLightsFile(form.startLights),
  };
}

/** The start lights section: none without any lamp wired. */
function trackLightsFile(form: TrackLightsForm): Pick<TrackFile, 'start_lights'> {
  const red = form.red.map(outputFile).filter((pin) => pin !== undefined);
  const green = outputFile(form.green);
  const yellow = outputFile(form.yellow);
  if (red.length === 0 && !green && !yellow) return {};
  return {
    start_lights: {
      ...(red.length > 0 ? { red } : {}),
      ...(green ? { green } : {}),
      ...(yellow ? { yellow } : {}),
      ...(form.yellowBlinks ? {} : { yellow_blinks: false }),
    },
  };
}

/** The fields of an OSRP device on the network. */
function tcpForm(
  controller: ControllerFile | undefined,
): Pick<TrackForm, 'tcpBy' | 'host' | 'tcpPort' | 'uid'> {
  if (controller?.kind !== 'osrp_tcp') return { tcpBy: 'uid', host: '', tcpPort: null, uid: '' };
  return 'uid' in controller
    ? { tcpBy: 'uid', host: '', tcpPort: null, uid: controller.uid }
    : { tcpBy: 'address', host: controller.host, tcpPort: controller.port ?? null, uid: '' };
}

/** The controller section: none for the simulator as an analog track,
 * the default. */
function controllerFile(form: TrackForm): Pick<TrackFile, 'controller'> {
  switch (form.controller) {
    case 'simulator':
      return form.simHalts || form.simOwnLights
        ? {
            controller: {
              kind: 'simulator',
              ...(form.simHalts ? { halts: true } : {}),
              ...(form.simOwnLights ? { own_start_lights: true } : {}),
            },
          }
        : {};
    case 'legacy_arduino_due':
      return { controller: { kind: 'legacy_arduino_due', port: form.port.trim() } };
    case 'osrp_serial':
      return {
        controller: { kind: 'osrp_serial', port: form.port.trim(), ...watchdogFile(form) },
      };
    case 'osrp_tcp':
      return { controller: { kind: 'osrp_tcp', ...tcpTarget(form), ...watchdogFile(form) } };
    case 'legacy_usb_box':
      return {
        controller: {
          kind: 'legacy_usb_box',
          ...(form.boxNumber === null ? {} : { box: form.boxNumber }),
        },
      };
  }
}

/** An OSRP device's watchdog time: left out if it is the usual. */
function watchdogFile(form: TrackForm): { watchdog_s?: number } {
  if (form.watchdogS === null) return {};
  const watchdog = roundSeconds(form.watchdogS);
  return watchdog === OSRP_WATCHDOG_S ? {} : { watchdog_s: watchdog };
}

/** Whether the form's watchdog time is one the service takes. */
function validWatchdog(value: NumberField): boolean {
  if (value === null) return true;
  const watchdog = roundSeconds(value);
  return (
    Number.isFinite(watchdog) && watchdog >= OSRP_WATCHDOG_MIN_S && watchdog <= OSRP_WATCHDOG_MAX_S
  );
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

/** A lane's timing points and speed trap; none without them. The
 * simulator keeps timing points without an input, as it needs none. */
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
export function timingPins(lane: LaneForm): PinForm[] {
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
        : { ...lane, timingPoints: [...lane.timingPoints, unwired()] },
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
export function refuelPins(lane: LaneForm): PinForm[] {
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
  return { ...form, chaosButtons: [...form.chaosButtons, noChaos()] };
}

export function removeChaosButton(form: TrackForm, index: number): TrackForm {
  return { ...form, chaosButtons: form.chaosButtons.filter((_, i) => i !== index) };
}

/** Adds a lane after the last, in a colour no lane has yet; at most 8. */
export function addLane(form: TrackForm): TrackForm {
  if (form.lanes.length >= MAX_LANES) return form;
  const used = new Set(form.lanes.map((lane) => lane.color.toLowerCase()));
  const color = laneColors.find((c) => !used.has(c)) ?? laneColors[0];
  const last = form.lanes[form.lanes.length - 1];
  const lane = {
    ...newLane(form.lanes.length),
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

export function trackProblems(form: TrackForm): Problem[] {
  const problems: Problem[] = [];
  if (!form.name.trim()) problems.push({ key: 'profiles.problem.name' });
  if (form.lanes.length < 1 || form.lanes.length > MAX_LANES) {
    problems.push({ key: 'profiles.problem.lane_count', params: { max: MAX_LANES } });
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
  problems.push(...wiringProblems(form));
  return problems;
}

/** Whether the controller is found by its serial port. */
export function hasPort(controller: ControllerFile['kind']): boolean {
  return controller === 'legacy_arduino_due' || controller === 'osrp_serial';
}

/** Inputs and outputs in range and used once each; real hardware needs
 * a sensor on every lane and the inputs of every refuel point, the legacy
 * controller a port and the USB box a box number. */
function wiringProblems(form: TrackForm): Problem[] {
  const problems: Problem[] = [];
  const legacy = form.controller !== 'simulator';
  const limits = pinLimits(form.controller);
  if (hasPort(form.controller) && !form.port.trim()) {
    problems.push({ key: 'profiles.problem.port' });
  }
  if (form.controller === 'osrp_tcp') {
    if (form.tcpBy === 'uid') {
      if (!validUid(form.uid)) problems.push({ key: 'profiles.problem.uid' });
    } else {
      if (!validHost(form.host)) problems.push({ key: 'profiles.problem.host' });
      if (!validTcpPort(form.tcpPort)) problems.push({ key: 'profiles.problem.tcp_port' });
    }
  }
  if (
    (form.controller === 'osrp_serial' || form.controller === 'osrp_tcp') &&
    !validWatchdog(form.watchdogS)
  ) {
    problems.push({ key: 'profiles.problem.watchdog' });
  }
  if (form.controller === 'legacy_usb_box') {
    const box = form.boxNumber;
    if (box !== null && (!Number.isInteger(box) || box < 1 || box > MAX_BOX_NUMBER)) {
      problems.push({ key: 'profiles.problem.box_number' });
    }
  }
  const inputs = new Set<number>();
  const outputs = new Set<number>();
  const inRange = (value: number, max: number) =>
    Number.isInteger(value) && value >= 1 && value <= max;
  /** Takes an input in range; false if it is out of range. */
  /** Takes an output in range; false if it is out of range. */
  const useOutput = (output: number): boolean => {
    if (!inRange(output, limits.output)) return false;
    if (outputs.has(output)) {
      problems.push({ key: 'profiles.problem.output_twice', params: { output } });
    } else {
      outputs.add(output);
    }
    return true;
  };
  const useInput = (input: number): boolean => {
    if (!inRange(input, limits.input)) return false;
    if (inputs.has(input)) {
      problems.push({ key: 'profiles.problem.input_twice', params: { input } });
    } else {
      inputs.add(input);
    }
    return true;
  };
  form.lanes.forEach((lane, index) => {
    const number = index + 1;
    if (legacy && lane.sensor.number === null) {
      problems.push({ key: 'profiles.problem.sensor', params: { number } });
    }
    const refuel = refuelPins(lane);
    if (legacy && refuel.some((pin) => pin.number === null)) {
      problems.push({ key: 'profiles.problem.refuel_inputs', params: { number } });
    }
    if (legacy && timingPins(lane).some((pin) => pin.number === null)) {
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
    for (const pin of [lane.sensor, lane.chaos, ...refuel, ...timingPins(lane)]) {
      if (pin.number !== null && !useInput(pin.number)) {
        problems.push({ key: 'profiles.problem.input', params: { number, max: limits.input } });
      }
    }
    const output = lane.power.number;
    if (output !== null && !useOutput(output)) {
      problems.push({ key: 'profiles.problem.output', params: { number, max: limits.output } });
    }
  });
  for (const pin of form.chaosButtons) {
    if (pin.number !== null && !useInput(pin.number)) {
      problems.push({ key: 'profiles.problem.chaos_input', params: { max: limits.input } });
    }
  }
  const lights = form.startLights;
  for (const pin of [...lights.red, lights.green, lights.yellow]) {
    if (pin.number !== null && !useOutput(pin.number)) {
      problems.push({ key: 'profiles.problem.light_output', params: { max: limits.output } });
    }
  }
  return problems;
}

// --- Races -------------------------------------------------------------------

export function newRaceForm(): RaceForm {
  return {
    name: '',
    scale: null,
    mode: 'laps',
    laps: 10,
    durationMin: 5,
    finish: 'each_driver',
    runningLap: 'continue',
    raceClock: 'runs',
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
    fuel: false,
    fuelConsumption: 5,
    fuelLow: 20,
    fuelRefuel: 'rate',
    fuelRate: 10,
    fuelAmount: 50,
    fuelDelayS: 1,
    fuelEmpty: 'laps_do_not_count',
    fuelPenaltyS: 5,
    startLights: false,
    lightsRace: true,
    lightsQualifying: true,
    lightsResume: true,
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

function startLightsForm(file: StartLightsFile | null | undefined): Partial<RaceForm> {
  if (!file) return {};
  return {
    startLights: true,
    lightsRace: file.race ?? true,
    lightsQualifying: file.qualifying ?? true,
    lightsResume: file.resume ?? true,
    lightsFalseStart: file.false_start ?? 'abort',
  };
}

function startLightsFile(form: RaceForm): StartLightsFile | null {
  if (!form.startLights) return null;
  return {
    race: form.lightsRace,
    qualifying: form.lightsQualifying,
    resume: form.lightsResume,
    false_start: form.lightsFalseStart,
  };
}

/** The meeting fields of the form for `meeting`. */
function meetingForm(meeting: MeetingFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!meeting) return {};
  if (meeting.format === 'rotation') {
    return { meeting: 'rotation', meetingRotation: meeting.rotation };
  }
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
  }
}

function fuelForm(file: FuelFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return {};
  const refuel = file.refuel;
  const empty = file.empty_tank;
  return {
    fuel: true,
    fuelConsumption: file.consumption_per_lap,
    fuelLow: file.low_level ?? form.fuelLow,
    fuelRefuel: refuel?.mode ?? form.fuelRefuel,
    fuelRate: refuel?.mode === 'rate' ? refuel.per_second : form.fuelRate,
    fuelAmount: refuel?.mode === 'amount' ? refuel.amount : form.fuelAmount,
    fuelDelayS: file.delay_s ?? form.fuelDelayS,
    fuelEmpty: empty?.mode ?? form.fuelEmpty,
    fuelPenaltyS: empty?.mode === 'penalty' ? empty.penalty_s : form.fuelPenaltyS,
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
    refuel,
    delay_s: roundSeconds(form.fuelDelayS ?? 0),
    empty_tank:
      form.fuelEmpty === 'penalty'
        ? { mode: 'penalty', penalty_s: roundSeconds(form.fuelPenaltyS ?? 0) }
        : { mode: 'laps_do_not_count' },
  };
}

const percent = (value: NumberField, zero = false): boolean =>
  value !== null && Number.isFinite(value) && (zero ? value >= 0 : value > 0) && value <= 100;

function fuelProblems(form: RaceForm): Problem[] {
  if (!form.fuel) return [];
  const problems: Problem[] = [];
  if (!percent(form.fuelConsumption)) problems.push({ key: 'profiles.problem.fuel_consumption' });
  if (!percent(form.fuelLow, true)) problems.push({ key: 'profiles.problem.fuel_low' });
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

export function raceFormFrom(file: RaceFile): RaceForm {
  const form = newRaceForm();
  const limit = file.practice?.time_limit_s;
  const length = file.qualifying?.length;
  const lane = file.qualifying?.lane;
  return {
    ...form,
    name: file.name,
    scale: file.scale ?? null,
    mode: file.mode.kind,
    laps: file.mode.kind === 'laps' ? file.mode.laps : form.laps,
    durationMin: file.mode.kind === 'time' ? minutes(file.mode.duration_s) : form.durationMin,
    finish: file.finish,
    runningLap: file.pause.running_lap,
    raceClock: file.pause.race_clock,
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

/** The file for a form without problems, with practice and qualifying
 * written out in full. */
export function raceFileFrom(form: RaceForm): RaceFile {
  const oneAtATime = form.qualifyingFormat === 'one_at_a_time';
  const meeting = meetingFile(form);
  const fuel = fuelFile(form);
  const start_lights = startLightsFile(form);
  const penalties = penaltiesFile(form);
  const pit_stops = pitStopsFile(form);
  const driver_changes = driverChangesFile(form);
  return {
    format: 'slotpilot.race',
    version: 1,
    name: form.name.trim(),
    mode: length(form.mode, form.laps, form.durationMin),
    finish: form.finish,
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
  if (form.scale !== null && !validScale(form.scale)) {
    problems.push({ key: 'profiles.problem.scale', params: { max: MAX_SCALE } });
  }
  if (lengthProblem(form.mode, form.laps, form.durationMin)) {
    problems.push({
      key: form.mode === 'laps' ? 'profiles.problem.laps' : 'profiles.problem.duration',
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
    ...penaltyProblems(form),
    ...pitStopProblems(form),
    ...driverChangeProblems(form),
  ];
}

/** The tabs of the track profile form; chaos buttons without a lane and
 * start lights at the controller only where there is hardware. */
export type TrackTab = 'general' | 'controller' | 'lanes' | 'chaos' | 'lights';

export function trackTabs(controller: ControllerFile['kind']): TrackTab[] {
  return controller === 'simulator'
    ? ['general', 'controller', 'lanes']
    : ['general', 'controller', 'lanes', 'chaos', 'lights'];
}

/** Which of the rows that only some lanes need the lane table shows:
 * each as soon as one lane needs it, and as many timing point rows as the
 * lane with the most. */
export interface LaneRows {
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
 * stops, start lights, penalties and driver changes. */
export const RACE_TABS = [
  'general',
  'race',
  'practice',
  'meeting',
  'fuel',
  'lights',
  'penalties',
  'changes',
] as const;
export type RaceTab = (typeof RACE_TABS)[number];
