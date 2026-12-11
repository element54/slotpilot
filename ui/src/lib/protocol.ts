// Messages from the SlotPilot service, mirroring
// crates/slotpilot-server/src/protocol.rs.

export type RaceStatus = 'setup' | 'running' | 'paused' | 'between_runs' | 'over';

/** What runs: practice, qualifying, a race, or a mini race (a race set up
 * without a race profile). */
export type SessionKind = 'practice' | 'qualifying' | 'race' | 'mini';

/** Whether `kind` is a race: one with a race profile or a mini race. */
export function isRace(kind: SessionKind): boolean {
  return kind === 'race' || kind === 'mini';
}

/** How a mini race lasts. */
export type MiniLength = { kind: 'laps'; laps: number } | { kind: 'time'; duration_s: number };

/** A race set up without a race profile. */
export interface MiniRace {
  length: MiniLength;
  /** Percent of a full tank used per lap; `null`: no fuel. */
  fuel_per_lap: number | null;
  start_lights: boolean;
}

export type Mode = { kind: 'laps'; laps: number } | { kind: 'time'; duration_ms: number };

export type Gap = { kind: 'laps'; laps: number } | { kind: 'time'; ms: number };

export interface Standing {
  lane: number;
  laps: number;
  last_lap_ms: number | null;
  best_lap_ms: number | null;
  finished: boolean;
  gap: Gap | null;
  /** The tank, in a race with fuel. */
  fuel: Fuel | null;
  /** Penalty time added to the driver's total. */
  penalty_ms: number;
  /** The times of the last laps (at most six), oldest first; the last is
   * lap `laps`. */
  recent_laps_ms: number[];
  /** The best lap before the last one; `null` before the second lap. */
  previous_best_lap_ms: number | null;
  /** Laps taken off by penalties; in qualifying, best laps struck. */
  laps_deducted: number;
  /** Classified last; passes no longer count. */
  disqualified: boolean;
  /** A stop-and-go still to serve, if any. */
  stop_and_go: StopAndGo | null;
  /** Pit stops made in the run (the heat). */
  pit_stops: number;
  /** Pit stops the race profile still requires; `null` without such a
   * rule, outside races, and for a driver done. */
  pit_stops_open: number | null;
  /** The driver change the race profile's plan has next for a team lane;
   * `null` without a plan, outside races, and for a driver done. Missing
   * from older services. */
  next_change?: NextChange | null;
}

/** A rule of driver changes: too few changes, a stint too long, too small
 * a share of the team's driving time. */
export type ChangeRule = 'min_changes' | 'max_stint' | 'min_share';

/** A planned driver change: who takes over, in how long on the race clock. */
export interface NextChange {
  driver: DriverRef;
  in_ms: number;
}

/** A stop-and-go a driver still has to serve. */
export interface StopAndGo {
  /** Laps the driver may still complete before it is replaced by its
   * time; 0: it must be served on the lap under way. */
  laps_left: number;
  /** How long the car has stood still for it so far; `null` while it does
   * not stand there. */
  stand_ms: number | null;
}

/** A penalty; times in ms. */
export type Penalty =
  | { kind: 'time'; time_ms: number }
  | { kind: 'laps'; laps: number }
  | { kind: 'stop_and_go' }
  | { kind: 'disqualified' };

export type PenaltyStatus = 'active' | 'pending' | 'served' | 'replaced' | 'revoked';

/** Who gave a penalty: race control, or the race profile for a false
 * start or a lane's chaos button. */
export type PenaltySource =
  'race_control' | 'false_start' | 'chaos' | 'pit_stops' | 'driver_changes';

/** A penalty given in the run under way or just over. */
export interface PenaltyEntry {
  id: number;
  /** The heat, counting from 0, in a race in heats. */
  heat: number | null;
  /** The standings row it is for: the lane, in qualifying the participant. */
  lane: number;
  penalty: Penalty;
  status: PenaltyStatus;
  /** The driver's laps when it was given. */
  lap: number;
  /** The catalog entry it came from, if any. */
  name: string | null;
  source: PenaltySource;
}

/** A correction of a lane's laps; laps count from 1 as the corrected
 * laps stand, times in ms. `split_lap`: the lap held a pass the sensor
 * missed and becomes two; `remove_lap`: the lap was no lap and its time
 * goes into the next; `set_lap_time`: the lap took `time_ms` and the next
 * gets the difference; `adjust_laps`: laps added (taken off if negative)
 * without times. */
export type Correction =
  | { kind: 'split_lap'; lap: number }
  | { kind: 'remove_lap'; lap: number }
  | { kind: 'set_lap_time'; lap: number; time_ms: number }
  | { kind: 'adjust_laps'; laps: number };

/** A correction made in the run under way or just over. */
export interface CorrectionEntry {
  id: number;
  /** The heat, counting from 0, in a race in heats. */
  heat: number | null;
  /** The standings row it is for: the lane, in qualifying the participant. */
  lane: number;
  correction: Correction;
  /** Taken back; it has no effect. */
  revoked: boolean;
}

/** The penalties of the chosen race profile. */
export interface PenaltyRules {
  catalog: { name: string; penalty: Penalty }[];
  stop_and_go: { stand_ms: number; within_laps: number; replacement_ms: number };
}

/** A tank as the race views show it. */
export interface Fuel {
  /** Percent of a full tank, rounded up: 0 only when empty. */
  percent: number;
  /** Fuel is flowing in right now. */
  refuelling: boolean;
  /** At or below the race profile's low level, but not empty. */
  low: boolean;
  empty: boolean;
  /** How many more laps count with this fuel, the lap that empties the
   * tank included. */
  laps_left: number;
  /** The race profile's low level, in whole percent. */
  low_level: number;
}

export interface DriverRef {
  id: number;
  name: string;
  /** Three characters, for narrow views. */
  short_name: string;
  /** How announcements say the name; `null`: as written. */
  spoken_name: string | null;
  /** Where the photo is served; `null` without one. */
  photo: string | null;
}

/** A team as race views show it. */
export interface TeamRef {
  /** The saved team; `null` for drivers put together for the lane only. */
  id: number | null;
  name: string;
  /** Three characters, for narrow views. */
  short_name: string;
  /** How announcements say the name; `null`: as written. */
  spoken_name: string | null;
}

export interface CarRef {
  id: number;
  name: string;
  /** The car's own scale as the denominator of 1:n, if it has one. */
  scale: number | null;
}

export interface Lane {
  /** `null`: show the lane number in the UI language. */
  name: string | null;
  /** `#rrggbb` */
  color: string;
  /** Who drives on this lane, if race control has assigned someone; with
   * a team, the driver at the controller. */
  driver: DriverRef | null;
  car: CarRef | null;
  /** The team on this lane, if a team drives. */
  team: TeamRef | null;
  /** Every driver of the team, in the order offered; empty for a single
   * driver. */
  drivers: DriverRef[];
  /** Where the car refuels in a race with fuel. */
  refuel: Refuel;
  /** The length of one lap on this lane in centimetres, if the track
   * profile gives it. */
  length_cm: number | null;
  /** The scale of the car on this lane as the denominator of 1:n, for
   * speeds scaled up: the race profile's, else the car's own, if any. */
  scale: number | null;
}

/** Where a lane's car refuels: over the start/finish sensor, over a refuel
 * sensor of its own, in a refuel zone, or not at all. */
export type Refuel = 'start_finish' | 'sensor' | 'zone' | 'none';

export interface ProfileRef {
  id: string;
  name: string;
}

/** Who speaks the announcements of a display: `auto` the service if it has
 * a voice for the display's language, else the browser; `server` only the
 * service; `browser` only the browser, with its own voices; `off` nobody. */
export type SpeechOutput = 'auto' | 'server' | 'browser' | 'off';

/** The speech output of every display: who speaks, the race events none
 * speaks, and the service's voice of each language (a language left out
 * has the default voice). Signal tones do not depend on it. */
export interface SpeechSettings {
  output: SpeechOutput;
  muted: string[];
  /** Race events spoken in their short form, without times, positions or
   * numbers. */
  short: string[];
  /** Whether race control sends the announcements without times to be
   * prepared ahead. */
  prepare: boolean;
  voices: Record<string, string>;
}

export interface Snapshot {
  type: 'snapshot';
  /** What runs, or is chosen for the next start. */
  kind: SessionKind;
  state: RaceStatus;
  /** The track profile of the race, or chosen for the next one. */
  track: ProfileRef & {
    lanes: Lane[];
    /** Whether the controller can switch the track power, as it says; the
     * simulator can. */
    power_relays: boolean;
    /** Whether the controller has chaos buttons, as it says; the simulator has. */
    chaos_buttons: boolean;
  };
  /** The race profile chosen for races. A mini race has none: `mode`,
   * `fuel` and the rest then come from the status's `mini`. */
  race_profile: ProfileRef;
  mode: Mode;
  /** Whether races under the race profile use fuel. */
  fuel: boolean;
  elapsed_ms: number;
  standings: Standing[];
  practice: {
    ranking: 'best_lap' | 'laps';
    /** `null`: open-ended. */
    time_limit_ms: number | null;
  };
  qualifying: {
    /** How long each participant drives. */
    length: Mode;
    /** One at a time: the lane everybody drives on; `null`: all at once. */
    lane: number | null;
    /** Lanes whose drivers drive in the current or next run. */
    run: number[];
  };
  /** The race in heats, if the race profile drives one; `null` for one
   * driver per lane. While a heat runs, `track.lanes` and `standings` show
   * that heat; between heats, the last heat driven. */
  meeting: Meeting | null;
  /** The start lights, if the race profile has them and they show
   * anything: red while they count down to a start or resume, green for a
   * few seconds after the start, yellow during a pause. */
  start_lights: StartLights | null;
  /** Whether the track power should be on: in setup and between runs, so
   * cars can drive to the grid, and while a run runs; off while the start
   * lights count down, during a pause, after the end and while an
   * interrupted run is offered. */
  track_power: boolean;
  /** Lanes without power for a while after a driver change. Missing from
   * older services. */
  power_cut?: number[];
  /** The chaos switches that are on, by lane counted from 0 (`null`: one
   * without a lane); nothing starts or resumes until they are off. */
  chaos_switches: (number | null)[];
  /** The penalties of the run under way or just over, also those taken
   * back; in a race in heats those of every heat. */
  penalties: PenaltyEntry[];
  /** The corrections of the run under way or just over, also those taken
   * back; in a race in heats those of every heat driven so far. */
  corrections: CorrectionEntry[];
  /** The final classification for the race views' winner screen, once a
   * race, a mini race, a qualifying or a race in heats (its overall
   * result) is over; `null` otherwise, and after practice. */
  podium: Podium | null;
}

/** What changes rarely: sent on connecting, whenever it changes, and
 * again after messages the connection missed. */
export interface Status {
  type: 'status';
  /** What the displays speak, as administrators set it. */
  speech: SpeechSettings;
  /** The track controller and how the connection to it stands. */
  controller: ControllerStatus;
  /** A run interrupted by a crash of the service, found on its start;
   * race control continues it (paused) or discards it. */
  recovery: Recovery | null;
  /** How a mini race is set up, kept while other kinds are chosen. */
  mini: MiniRace;
  /** The penalty catalog and stop-and-go rules of what is chosen. */
  penalty_rules: PenaltyRules;
  /** The profiles to choose from in setup. */
  profiles: { tracks: ProfileRef[]; races: ProfileRef[] };
}

/** The final classification of a run that is over. */
export interface Podium {
  /** `qualifying`: ranked by best lap, the first on pole. */
  ranking: 'race' | 'qualifying';
  /** In classification order. */
  entries: PodiumEntry[];
  /** The track record, if a lap of the run beat it. */
  track_record: RecordBeaten | null;
}

/** One driver of the final classification; times in ms. */
export interface PodiumEntry {
  /** Counting from 1. */
  position: number;
  /** Counting from 0; `null` in the overall result of a race in heats. */
  lane: number | null;
  driver: DriverRef | null;
  /** The team's name, if a team drove; `driver` then started. */
  team?: string | null;
  laps: number;
  /** When the last counted lap was completed, penalties included; the
   * heats added up in a race in heats. `null` before the first lap and in
   * qualifying. */
  time_ms: number | null;
  best_lap_ms: number | null;
  disqualified: boolean;
}

/** A track record beaten in a run, and the record before it; times in ms. */
export interface RecordBeaten {
  /** Counting from 0; `null` in a race in heats. */
  lane: number | null;
  driver: DriverRef | null;
  time_ms: number;
  previous_ms: number;
}

/** The track controller and how the connection to it stands. */
export interface ControllerStatus {
  /** `legacy_arduino_due` and `osrp_serial` are on a serial port,
   * `osrp_tcp` on the network. */
  kind: 'simulator' | 'legacy_arduino_due' | 'legacy_usb_box' | 'osrp_serial' | 'osrp_tcp';
  /** The serial port of a controller that has one. */
  port: string | null;
  /** The box number of a USB box: the one the track profile names, or the
   * one found once connected. */
  box_number: number | null;
  /** The network address of a device on the network: the one the track
   * profile names, or the one found once connected. */
  address: string | null;
  /** The uid of a device the track profile names by it. */
  uid: string | null;
  /** `failed` is tried again every few seconds. */
  /** `testing`: an administrator tests a connector, which may need the
   * port; the service connects again when the test is over. */
  state: 'connecting' | 'connected' | 'failed' | 'testing';
  /** Why it is not connected, if it failed. */
  error: ControllerError | null;
  /** The system's own words about the failure, for finding the cause. */
  detail: string | null;
}

export type ControllerError =
  | 'port'
  | 'not_found'
  | 'several_boxes'
  | 'access'
  | 'io'
  | 'no_answer'
  | 'unknown_board'
  | 'wiring'
  | 'lost'
  | 'unreachable'
  | 'not_announced'
  | 'wrong_device';

/** Which start lights are on. */
export interface StartLights {
  /** Red lights on, 0 to 5; above 0 only during a countdown. */
  red: number;
  green: boolean;
  yellow: boolean;
}

/** A run interrupted by a crash, as race control is asked about it. */
export interface Recovery {
  kind: SessionKind;
  track: string;
  race_profile: string;
  /** When the run began, UTC. */
  started_at: string;
  /** How far the run got, in ms of race time. */
  elapsed_ms: number;
}

export type Rotation = 'sequential' | 'alternating';
export type Seeding = 'consecutive' | 'spread';

/** How the drivers are put into heats, as in the race profile file. */
export type MeetingFormat =
  | { format: 'rotation'; rotation: Rotation }
  | {
      format: 'heats_and_final';
      seeding: Seeding;
      heat_rotation: Rotation | null;
      finalists: number | null;
      final_rotation: Rotation | null;
    };

/** How the start order of a race in heats is decided. */
export type StartOrder = 'random' | 'manual' | 'qualifying';

export interface Entrant {
  /** The driver, or the one of a team who starts each heat; entrants go by
   * this driver's id. */
  driver: DriverRef;
  car: CarRef | null;
  /** The team, if a team enters; missing from older services. */
  team?: TeamRef | null;
  /** Every driver of a team, the starter first; empty for one driver. */
  drivers?: DriverRef[];
}

export type Round = 'heats' | 'final';

export interface Heat {
  round: Round;
  /** Who drives on which lane, by driver id; empty lanes have no seat. */
  seats: { lane: number; driver: number }[];
  driven: boolean;
}

export interface MeetingStanding {
  driver: number;
  /** Completed laps, added up over the heats. */
  laps: number;
  /** When the last lap of each heat was completed, added up. */
  time_ms: number;
  best_lap_ms: number | null;
  /** Drives or drove the final. */
  finalist: boolean;
  /** Heats driven. */
  heats: number;
}

export interface Meeting {
  format: MeetingFormat;
  order: StartOrder;
  /** Whether a qualifying result exists to take the start order from. */
  qualifying_result: boolean;
  /** In setup in start order; during the race in the order it started with. */
  entrants: Entrant[];
  /** Planned so far, in driving order; the final is added after the heats. */
  heats: Heat[];
  /** The heat under way or next to start; `null` in setup and when over. */
  current_heat: number | null;
  /** Best first; finalists first, by the final. */
  standings: MeetingStanding[];
  /** Each round on its own: the heats, and the final once planned. */
  rounds: { round: Round; standings: MeetingStanding[] }[];
}

/** An event worth announcing; lanes count from 0, times in ms. */
export type Announcement =
  | {
      kind:
        | 'race_started'
        | 'race_restarted'
        | 'race_paused'
        | 'race_resumed'
        | 'race_discarded'
        | 'time_up';
    }
  | { kind: 'race_over'; winner: number | null }
  /** A heat of a race in heats is over; `heat` counts from 1. */
  | { kind: 'heat_over'; heat: number }
  /** A heat was dropped without a result and is driven again. */
  | { kind: 'heat_discarded'; heat: number }
  /** A race in heats is over; `winner` leads the overall standings. */
  | { kind: 'meeting_over'; winner: DriverRef | null }
  | { kind: 'lap_completed'; lane: number; lap: number; time_ms: number }
  | { kind: 'personal_best' | 'fastest_lap'; lane: number; time_ms: number }
  /** The fastest lap ever saved on the track profile, beaten. */
  | { kind: 'track_record'; lane: number; time_ms: number }
  /** The highest speed of the run (of the heat) through a speed trap,
   * once an earlier one is beaten: the model's own, and the car's scale
   * to scale it up, if known. */
  | { kind: 'top_speed'; lane: number; speed_mm_s: number; scale: number | null }
  /** The car of `lane` made a pit stop, standing `stood_ms` at its refuel
   * point. */
  | { kind: 'pit_stop'; lane: number; stood_ms: number }
  /** The team car of `lane` went to `driver`, by race control or as
   * planned. */
  | { kind: 'driver_change'; lane: number; driver: DriverRef }
  /** The planned change of the team car of `lane` to `driver` is due; it
   * is made at the car's next pit stop. */
  | { kind: 'driver_change_due'; lane: number; team: TeamRef; driver: DriverRef }
  /** The team on `lane` broke a rule of driver changes (about `driver`, if
   * one); race control decides. */
  | {
      kind: 'driver_change_rule';
      lane: number;
      rule: ChangeRule;
      driver: DriverRef | null;
    }
  /** The plan hands the team car of `lane` to `driver` in `in_s` seconds. */
  | { kind: 'driver_change_soon'; lane: number; team: TeamRef; driver: DriverRef; in_s: number }
  | { kind: 'lead_change' | 'final_lap' | 'fuel_low' | 'fuel_empty'; lane: number }
  | { kind: 'finished'; lane: number; position: number }
  /** A chaos button paused the race: the one of `lane`, or one without a
   * lane (`null`), e.g. a marshal's. */
  | { kind: 'chaos_called'; lane: number | null }
  /** The connection to the track controller broke, which paused the race. */
  | { kind: 'connection_lost' }
  /** A car passed start/finish while the start lights were red;
   * `aborted`: the countdown stopped, else the start goes ahead. */
  | { kind: 'false_start'; lane: number; aborted: boolean }
  /** The driver of `lane` got `penalty`. */
  | { kind: 'penalty'; lane: number; penalty: Penalty }
  /** The driver of `lane` served a stop-and-go. */
  | { kind: 'stop_and_go_served'; lane: number }
  /** In a qualifying one at a time, the run of the driver of `lane` is
   * over; they stand in `position` (from 1) for now. */
  | { kind: 'qualifying_run_over'; lane: number; position: number };

export interface AnnouncementsMessage {
  type: 'announcements';
  events: Announcement[];
}

export type ErrorCode =
  | 'bad_message'
  | 'not_allowed'
  | 'unknown_lane'
  | 'unknown_profile'
  | 'no_profiles'
  | 'unknown_driver'
  | 'unknown_car'
  | 'unknown_team'
  /** A driver is listed twice on a lane. */
  | 'driver_twice'
  /** A race in heats needs at least one driver. */
  | 'no_entrants'
  /** The message needs a login with a suitable role. */
  | 'unauthorized'
  /** The track controller is not connected, so nothing can start. */
  | 'not_connected'
  /** The simulator is not the track's controller. */
  | 'not_simulated'
  | 'chaos_switch_on'
  /** The settings do not make a valid race, e.g. a mini race of 0 laps. */
  | 'invalid';

export interface ErrorMessage {
  type: 'error';
  code: ErrorCode;
}

/** Follows a snapshot with a pass; answered with `probe_ack` once drawn. */
export interface ProbeMessage {
  type: 'probe';
  id: number;
}

export type ServerMessage = Snapshot | Status | AnnouncementsMessage | ErrorMessage | ProbeMessage;

export type RaceCommand =
  | 'start'
  | 'pause'
  | 'resume'
  | 'end'
  | 'end_run'
  | 'discard_heat'
  | 'back_to_setup'
  | 'discard'
  | 'restart';

export type ClientMessage =
  | { type: RaceCommand }
  /** Stop all lanes: pauses what runs. Needs no login. */
  | { type: 'chaos' }
  /** The snapshot before `probe` `id` was drawn on `display`. Needs no login. */
  | { type: 'probe_ack'; id: number; display: string }
  /** The car stays on the sensor (e.g. to refuel) until `sim_leave`. */
  | { type: 'sim_pass' | 'sim_leave'; lane: number }
  /** The car of `lane` reaches its refuel sensor or refuel zone, until
   * `sim_refuel_exit`; ignored on lanes that refuel elsewhere. */
  | { type: 'sim_refuel_enter' | 'sim_refuel_exit'; lane: number }
  /** The car of `lane` passes its next timing point, in turn, and its
   * speed trap of sensors, if it has them. */
  | { type: 'sim_sector'; lane: number }
  /** Simulates a chaos button: the one of `lane`, or without `lane` one
   * that belongs to no lane. */
  | { type: 'sim_chaos'; lane?: number }
  | { type: 'select_track' | 'select_race'; id: string }
  | { type: 'reload_profiles' }
  /** Continue the run interrupted by a crash, paused; or throw it away. */
  | { type: 'recover_run' | 'discard_recovery' }
  | { type: 'select_kind'; kind: SessionKind }
  | { type: 'set_mini'; mini: MiniRace }
  /** Puts a driver (`driver` starts) and a car on `lane`; a team drives
   * with `team` (a saved one) or `co_drivers` (the others, in order). */
  | {
      type: 'assign_lane';
      lane: number;
      driver: number | null;
      car: number | null;
      team?: number | null;
      co_drivers?: number[];
    }
  /** Hands the team car of `lane` to `driver`, one of its drivers. */
  | { type: 'change_driver'; lane: number; driver: number }
  | { type: 'set_entrants'; entrants: EntrantInput[] }
  | { type: 'set_start_order'; order: StartOrder }
  | { type: 'draw_start_order' }
  /** Gives a penalty to standings row `lane` (in qualifying the
   * participant); in a race in heats in `heat` (from 0), else the heat on
   * show. `name`: the catalog entry it came from. */
  | { type: 'give_penalty'; lane: number; heat?: number; penalty: Penalty; name?: string }
  /** Takes penalty `id` back (of `heat` in a race in heats). */
  | { type: 'revoke_penalty'; id: number; heat?: number }
  /** Corrects the laps of standings row `lane` (in qualifying the
   * participant); in a race in heats in `heat`, else the heat on show. */
  | { type: 'correct'; lane: number; heat?: number; correction: Correction }
  /** Takes correction `id` back (of `heat` in a race in heats); only the
   * latest of its lane. */
  | { type: 'revoke_correction'; id: number; heat?: number };

/** A driver and their car, by id. */
export interface EntrantInput {
  driver: number;
  car: number | null;
  /** A saved team entering, and its other drivers. */
  team?: number | null;
  co_drivers?: number[];
}

/** Reads a message from the service; `null` if it is not one. */
export function parseServerMessage(text: string): ServerMessage | null {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof value !== 'object' || value === null) return null;
  const type = (value as { type?: unknown }).type;
  return type === 'snapshot' ||
    type === 'status' ||
    type === 'announcements' ||
    type === 'error' ||
    type === 'probe'
    ? (value as ServerMessage)
    : null;
}
