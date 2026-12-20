// Track and race profiles: their files, as schemas/ in the repository
// describes them and crates/slotpilot-store/src/profile/ reads them (the
// types come from the service's specification, `api-types.ts`), and the
// forms that edit them. Files hold times in seconds; the forms show
// lap times in seconds and durations in minutes.

export { blocking } from './shared';
export type { Problem, Profile } from './shared';
export {
  addStartLight,
  connectionFile,
  connectionFormFrom,
  defaultDevice,
  DEVICE_ID,
  hasClock,
  hasLamp,
  hasPort,
  lampOf,
  mainDevice,
  MAX_BOX_NUMBER,
  MAX_DEVICES,
  MAX_INPUT,
  MAX_OUTPUT,
  MAX_START_LIGHTS,
  newDeviceForm,
  newStartLight,
  pinLimits,
  RED_LIGHTS,
  removeStartLight,
  trackLights,
  withLightType,
} from './devices';
export type {
  DeviceFile,
  DeviceForm,
  LampFile,
  LampForm,
  Level,
  OnFailure,
  StartLightForm,
  TrackLight,
} from './devices';
export {
  addChaosButton,
  addStartButton,
  addLane,
  addTimingPoint,
  hasWiredDevice,
  laneRows,
  MAX_BOUNCE,
  MAX_LANES,
  MAX_TIMING_POINTS,
  newTrackForm,
  REFUEL_KINDS,
  removeChaosButton,
  removeStartButton,
  START_HOLD_MAX_S,
  START_HOLD_MIN_S,
  removeLane,
  removeTimingPoint,
  SIMULATOR_LANES,
  SPEED_TRAP_KINDS,
  trackFileFrom,
  trackFormFrom,
  trackProblems,
  trackTabs,
} from './track';
export type {
  ChaosForm,
  Grid,
  InputFile,
  LaneFile,
  LaneForm,
  OutputFile,
  PinForm,
  SeenDevicePins,
  SeenPins,
  TrackFile,
  TrackForm,
  TrackTab,
} from './track';
export {
  chooseMeeting,
  chooseRaceClock,
  chooseRaceFormat,
  knockoutRace,
  knocksOut,
  LANE_OFF_DELAY_MAX_S,
  newRaceForm,
  pausesCostLaps,
  placesByDistance,
  PURSUIT_MAX_GAP_S,
  pursuitAllowed,
  RACE_TABS,
  raceFileFrom,
  raceFormat,
  raceFormFrom,
  raceProblems,
  startModeChoice,
  startModeChoices,
} from './race';
export type {
  Finish,
  PracticeRanking,
  PursuitOrder,
  RaceClock,
  RaceFile,
  RaceForm,
  RaceRanking,
  RaceTab,
  Rotation,
  Seeding,
  StartMode,
  StartModeChoice,
  StartOccasion,
} from './race';
export {
  fuelTireRows,
  MAX_STYLE_FACTOR,
  rainTiresShown,
  remindersFromText,
  remindersText,
  styleShown,
  tidyReminders,
} from './raceFuel';
export type { FuelTireRow, StyleReference } from './raceFuel';
export { PENALTY_KINDS } from './racePenalties';
export type { ChangeRuleForm, PenaltyFile, PenaltyForm } from './racePenalties';
