// Race profiles: their files and the form that edits them. Fuel, tires,
// driving style and rain are in `raceFuel.ts`; penalties, pit stops and
// driver changes in `racePenalties.ts`.

import { scaleProblem } from '../scale';
import {
  minutes,
  positiveSeconds,
  roundSeconds,
  seconds,
  wholeAtLeastOne,
  type NumberField,
  type Problem,
  type Schemas,
} from './shared';
import { MAX_LANES } from './track';
import {
  STYLE_DEFAULTS,
  drivingStyleFile,
  drivingStyleForm,
  drivingStyleProblems,
  fuelFile,
  fuelForm,
  fuelProblems,
  rainFile,
  rainForm,
  rainProblems,
  tireProblems,
  tiresFile,
  tiresForm,
  zeroOrMoreSeconds,
  type EmptyTankFile,
  type RefuelFile,
  type StyleReference,
  type WornFile,
} from './raceFuel';
import {
  STOP_AND_GO,
  driverChangeProblems,
  driverChangesFile,
  driverChangesForm,
  penaltiesFile,
  penaltiesForm,
  penaltyProblems,
  pitStopProblems,
  pitStopsFile,
  pitStopsForm,
  type ChangeRuleForm,
  type PenaltyFile,
  type PenaltyForm,
} from './racePenalties';

type LengthFile = Schemas['RaceProfileLength'];

export type Finish = RaceFile['finish'];
/** What a time race does when its time runs out. */
export type TimeEnd = NonNullable<RaceFile['time_end']>;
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

type KnockoutFile = NonNullable<RaceFile['knockout']>;
type PursuitFile = NonNullable<RaceFile['pursuit']>;
export type PursuitOrder = PursuitFile['order'];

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
  /** How a time race ends: finishing the lap, or the metre lap. Kept, but
   * only written for the metre lap, whatever the length. */
  timeEnd: TimeEnd;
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
  /** Whether a race or heat starts by button only once every lane with a
   * driver said it is ready (on a track with ready buttons). */
  startWhenReady: boolean;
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

/** Whether the form's race ends with the metre lap: a time race, not a
 * knock-out race, whose time end says so. Its finish has no effect then. */
export function endsWithMetreLap(
  form: Pick<RaceForm, 'mode' | 'knockout' | 'meeting' | 'timeEnd'>,
): boolean {
  return form.mode === 'time' && !knockoutRace(form) && form.timeEnd === 'metre_lap';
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
    // A race profile made anew ends a time race with the metre lap.
    timeEnd: 'metre_lap',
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
    startWhenReady: false,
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
    // Profiles from before the choice finish the lap.
    timeEnd: file.time_end ?? 'finish_lap',
    ranking: file.ranking ?? 'distance',
    laneOffOn: laneOff != null,
    laneOffDelayS: laneOff?.delay_s ?? LANE_OFF_DELAY_S,
    bounceNotice: file.sensor_bounce_notice ?? true,
    startWhenReady: file.start_when_ready ?? false,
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
    ...(form.timeEnd === 'metre_lap' ? { time_end: form.timeEnd } : {}),
    // A knock-out race places by going out and a bracket by its duels, so
    // both by distance in their file.
    ...(form.ranking === 'consistency' && !placesByDistance(form) ? { ranking: form.ranking } : {}),
    ...(knockout ? { knockout } : {}),
    ...(pursuit ? { pursuit } : {}),
    ...(form.laneOffOn
      ? { lane_off_at_finish: { delay_s: roundSeconds(form.laneOffDelayS ?? 0) } }
      : {}),
    ...(form.bounceNotice ? {} : { sensor_bounce_notice: false }),
    ...(form.startWhenReady ? { start_when_ready: true } : {}),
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
