// The JSON HTTP API of the SlotPilot service: a method per request the UI
// makes. The types of what goes over the wire come from the service's
// OpenAPI specification (`api-types.ts`, made by `pnpm gen:api` from
// schemas/openapi.json); the names here are aliases of them, kept for the
// rest of the UI.

import { licenseEntries, type About, type LicenseEntry } from './about';
import type { components } from './api-types';
import type { MessageKey, Params } from './i18n';
import type { Profile, RaceFile, TrackFile } from './profiles';
import type { ControllerStatus, SpeechOutput } from './protocol';
import type { RosterKind } from './transfer';
import type { ControllerInfo, IoLevels, PinName } from './wiring';

/** The components of the service's OpenAPI specification
 * (`schemas/openapi.json`), as `pnpm gen:api` made them into types. */
type Schemas = components['schemas'];

export type Role = Schemas['Role'];

export const roles: readonly Role[] = ['admin', 'race_control'];

/** The shortest password the service accepts. */
export const MIN_PASSWORD_CHARS = 8;

export type User = Schemas['User'];

/** How long a login may be set to last, in hours: 1 hour to 30 days. */
export const MIN_SESSION_LIFETIME_H = 1;
export const MAX_SESSION_LIFETIME_H = 30 * 24;

/** Service settings that administrators change: how long a new login
 * lasts, in hours. */
export type Settings = Schemas['LoginSettings'];

/** What the service opens in a browser on its machine after the start:
 * nothing, the start page, or a preset by its slug. */
export interface BrowserSettings {
  open: 'off' | 'home' | 'preset';
  /** The preset's slug, with `open: 'preset'`. */
  preset: string | null;
}

/** What the displays speak (see `SpeechSettings` of the protocol). */
export interface SpeechChoice {
  output: SpeechOutput;
  /** Race event kinds that no display speaks. */
  muted: string[];
  /** Race event kinds spoken in their short form. */
  short: string[];
  /** Whether announcements without times are prepared ahead. */
  prepare: boolean;
  /** The voice of each language by its code; a language left out has the
   * default voice. */
  voices: Record<string, string>;
}

/** The speech settings as the service has them, with the engines it found. */
export interface SpeechSettingsReply extends SpeechChoice {
  engines: { piper: boolean; espeak: boolean };
}

/** Where this browser stands; `setup`: no user exists yet, create the
 * first administrator. */
export type Me = Schemas['Me'];

export type ApiErrorCode = Schemas['ErrorCode'];

/** Every code the UI knows; one the service sends that is not among them
 * reads as `internal`. A record, so the compiler finds a code missing. */
const knownCodes: Record<ApiErrorCode, true> = {
  bad_request: true,
  unauthorized: true,
  forbidden: true,
  setup_done: true,
  wrong_credentials: true,
  too_many_attempts: true,
  invalid_name: true,
  password_too_short: true,
  password_too_long: true,
  name_taken: true,
  unknown_user: true,
  last_admin: true,
  own_account: true,
  invalid_lifetime: true,
  unknown_driver: true,
  unknown_car: true,
  unknown_team: true,
  driver_twice: true,
  empty_name: true,
  invalid_short_name: true,
  invalid_scale: true,
  unsupported_photo: true,
  photo_too_large: true,
  unknown_profile: true,
  invalid_profile: true,
  profile_in_use: true,
  last_profile: true,
  name_too_long: true,
  unknown_preset: true,
  unknown_voice: true,
  unknown_result: true,
  no_run: true,
  text_too_long: true,
  speech_unavailable: true,
  speech_busy: true,
  not_in_setup: true,
  not_connected: true,
  unknown_lane: true,
  no_relay: true,
  test_running: true,
  test_not_running: true,
  unsupported: true,
  invalid_backup: true,
  backup_too_new: true,
  backup_too_large: true,
  invalid_roster: true,
  profile_exists: true,
  unknown_entry: true,
  unknown_penalty: true,
  penalty_revoked: true,
  penalty_not_allowed: true,
  unknown_correction: true,
  correction_not_allowed: true,
  no_such_lap: true,
  invalid_lap_time: true,
  invalid_laps: true,
  not_latest_correction: true,
  run_under_way: true,
  catalog_unavailable: true,
  voice_exists: true,
  download_running: true,
  invalid_voice: true,
  voice_too_large: true,
  too_large: true,
  not_found: true,
  method_not_allowed: true,
  internal: true,
};

const errorCodes: readonly string[] = Object.keys(knownCodes);

/** An OSRP device found on the network; mirrors `OsrpDeviceDto` in
 * crates/slotpilot-server/src/diag_api.rs. */
export interface OsrpDevice {
  uid: string;
  name: string | null;
  board: string | null;
  firmware: string | null;
  proto: string | null;
  host: string;
  port: number;
  addresses: string[];
}

/** The connector to test; mirrors `StartBody` in
 * crates/slotpilot-server/src/diag_api.rs. */
export type ConnectorTestSpec =
  | { kind: 'simulator'; lanes: number; raw: boolean }
  | {
      kind: 'legacy_arduino_due' | 'osrp_serial';
      port: string;
      /** Each lane's start/finish sensor, by input number. */
      sensors: number[];
      /** Chaos buttons, by input number. */
      chaos: number[];
      active: 'low' | 'high';
      raw: boolean;
    }
  | ({
      kind: 'osrp_tcp';
      /** Each lane's start/finish sensor, by pin. */
      sensors: number[];
      /** Chaos buttons, by pin. */
      chaos: number[];
      active: 'low' | 'high';
      raw: boolean;
    } & ({ host: string; port?: number } | { uid: string }))
  | {
      kind: 'legacy_usb_box';
      /** Missing: the only box plugged in. */
      box_number?: number;
      /** Each lane's start/finish sensor, by input number. */
      sensors: number[];
      /** Chaos buttons, by input number. */
      chaos: number[];
      active: 'low' | 'high';
      raw: boolean;
    };

/** What the connector test logs; mirrors `LogItem` in
 * crates/slotpilot-server/src/connector_test.rs. Lanes and chaos buttons
 * count from 0; `at_ms` is on the controller clock. */
export type ConnectorLogItem =
  | {
      kind: 'connecting';
      controller: ControllerStatus['kind'];
      port: string | null;
      /** The box number asked for, if any. */
      box_number: number | null;
    }
  /** `box_number`: the USB box's own. */
  | { kind: 'connected'; inputs: number; outputs: number; box_number: number | null }
  | { kind: 'failed'; error: ControllerStatus['error']; detail: string | null }
  | { kind: 'lost'; detail: string | null }
  | { kind: 'stopped'; idle: boolean }
  | { kind: 'pass'; lane: number; at_ms: number }
  | { kind: 'leave'; lane: number; at_ms: number }
  | { kind: 'chaos'; button: number | null; lane: number | null; at_ms: number }
  | { kind: 'chaos_released'; button: number; at_ms: number }
  | { kind: 'inputs'; changed: { input: number; high: boolean }[]; at_ms: number }
  | { kind: 'events_lost'; count: number }
  | { kind: 'power_cut'; at_ms: number }
  | { kind: 'sent'; hex: string }
  | { kind: 'received'; hex: string }
  | { kind: 'outputs'; outputs: boolean[] | null };

export type ConnectorLogEntry = ConnectorLogItem & {
  seq: number;
  /** Host time since the test started, for reading the log only. */
  since_start_ms: number;
};

export type ConnectorTestState =
  'idle' | 'connecting' | 'connected' | 'failed' | 'lost' | 'stopped';

/** The pins of a device as last seen; mirrors `KnownPinsDto` in
 * crates/slotpilot-server/src/app.rs. */
export interface KnownPins {
  device_id: string;
  pins: PinName[];
  /** When it was connected last, in seconds since the Unix epoch. */
  seen_at_s: number;
}

/** How the connector test stands; mirrors `TestStatus` in
 * crates/slotpilot-server/src/connector_test.rs. */
export interface ConnectorTestStatus {
  kind: ControllerStatus['kind'] | null;
  port: string | null;
  box_number: number | null;
  state: ConnectorTestState;
  lanes: number;
  io: IoLevels | null;
  /** The pins the controller names, once connected; empty if none. */
  pins: PinName[];
  /** Whether the outputs are set directly. */
  direct_outputs: boolean;
  clock_ms: number | null;
  /** Whether raw bytes are logged. */
  raw: boolean;
  entries: ConnectorLogEntry[];
  /** The `seq` to ask for next. */
  next: number;
}

/** What the page for testing the track profile shows; mirrors
 * `Diagnostics` in crates/slotpilot-server/src/app.rs. */
export interface TrackDiagnostics {
  track: { id: string; name: string };
  controller: ControllerStatus;
  /** The controller clock, in ms. */
  clock_ms: number | null;
  /** `null` for a controller without inputs and outputs, such as the
   * simulator, or one not connected. */
  io: IoLevels | null;
  /** What the controller is and can do; `null` while not connected. */
  info: ControllerInfo | null;
  /** The track power per lane, as last switched. */
  power: boolean[];
  /** Whether relays may be switched now. */
  can_switch: boolean;
  /** How long passes took to show, per display. */
  latency: DisplayLatency[];
  /** Whether passes are measured: off until an administrator switches it
   * on, and after a restart of the service. */
  latency_on: boolean;
}

/** One pass shown on one display, all times in ms; mirrors `Measurement`
 * in crates/slotpilot-server/src/latency.rs. */
export interface LatencyMeasurement {
  display: string;
  /** Counting from 0. */
  lane: number;
  /** How old the pass was when it arrived from the controller. */
  controller_ms: number;
  /** From its arrival until the service sent the snapshot. */
  service_ms: number;
  /** From sending until the browser said it drew it. */
  round_trip_ms: number;
  /** The sum: at most this long until it showed. */
  total_ms: number;
}

/** A display's measurements summed up, in ms. */
export interface DisplayLatency {
  display: string;
  count: number;
  median_ms: number;
  max_ms: number;
  /** How many took longer than the 200 ms allowed. */
  over_limit: number;
  last: LatencyMeasurement;
}

/** The largest photo the service takes, in bytes. */
export const MAX_PHOTO_BYTES = 25 * 1024 * 1024;

export interface DriverInput {
  name: string;
  /** Exactly three characters. */
  short_name: string;
  /** How announcements should say the name; `null`: as written. */
  spoken_name: string | null;
}

export interface Driver extends DriverInput {
  id: number;
  /** Where the photo is served; `null` without one. */
  photo: string | null;
}

/** A team as its form edits it; `members` are driver ids in the order
 * they usually drive. */
export interface TeamInput {
  name: string;
  /** Exactly three characters. */
  short_name: string;
  /** How announcements should say the name; `null`: as written. */
  spoken_name: string | null;
  members: number[];
}

export interface Team extends TeamInput {
  id: number;
}

export interface CarInput {
  name: string;
  maker: string | null;
  model: string | null;
  /** The denominator of 1:n, e.g. 32. */
  scale: number | null;
  /** E.g. "GT3". */
  class: string | null;
}

export interface Car extends CarInput {
  id: number;
}

/** A saved race view: `settings` as `presetSettings` in views/route.ts
 * writes them. */
export interface Preset {
  slug: string;
  name: string;
  settings: Record<string, unknown>;
}

export type SpeechEngine = 'piper' | 'espeak-ng';

/** A voice of the service's speech output. */
export interface Voice {
  id: string;
  /** The language it speaks; `null`: every language. */
  language: string | null;
  engine: SpeechEngine;
}

/** An announcement for the service to prepare ahead. */
export interface PrepareItem {
  language: string;
  /** `null`: the language's default voice. */
  voice: string | null;
  text: string;
}

/** How much the speech cache holds, and how far the preparation got. */
export interface SpeechCache {
  files: number;
  bytes: number;
  prepared: { enabled: boolean; total: number; done: number };
}

/** A Piper voice of the catalogue on the internet. */
export interface CatalogVoice {
  id: string;
  /** The language code, e.g. `de`. */
  language: string;
  /** Language and region, e.g. `de_DE`. */
  locale: string;
  name: string;
  /** `x_low`, `low`, `medium` or `high`. */
  quality: string;
  speakers: number;
  size_bytes: number;
}

/** A Piper voice in the service's voices folder. */
export interface InstalledVoice {
  id: string;
  language: string;
  size_bytes: number;
}

/** The voice download under way or the last one. */
export interface VoiceDownload {
  id: string;
  language: string;
  state: 'running' | 'done' | 'failed';
  done_bytes: number;
  total_bytes: number;
  /** Why it failed: the server was not reached, the file is not what the
   * catalogue says, or it could not be written. */
  error: 'network' | 'checksum' | 'write' | null;
  detail: string | null;
}

export interface InstalledVoices {
  voices: InstalledVoice[];
  download: VoiceDownload | null;
}

/** The voices that speak `language`, the default first. */
export function voicesFor(voices: Voice[], language: string): Voice[] {
  return voices.filter((voice) => voice.language === null || voice.language === language);
}

/** Where the service draws `text` as a QR code (SVG). */
export function qrUrl(text: string): string {
  return `/api/qr?${new URLSearchParams({ text })}`;
}

export type ResultKind = Schemas['ResultKind'];
export type ResultProfile = Schemas['ResultProfile'];
export type ResultLength = Schemas['ResultLength'];
export type ResultHeat = Schemas['ResultHeat'];
export type ResultDriver = Schemas['ResultDriver'];

/** One row of a result; times in seconds. */
export type ResultEntry = Schemas['RaceResultEntry'];

/** A pit stop: a stop at the lane's refuel point long enough to count. */
export type ResultPitStop = NonNullable<ResultEntry['pit_stops']>[number];

/** What one lap measured besides its time; seconds and metres per second. */
export type ResultLapTiming = NonNullable<ResultEntry['lap_timing']>[number];

/** What a penalty in a result takes; times in seconds. */
export type ResultPenaltyKind = Schemas['ResultPenaltyKind'];
export type ResultPenalty = Schemas['RaceResultPenalty'];

/** What a correction in a result did; laps count from 1 as the corrected
 * laps stood when it was made, times in seconds. */
export type ResultCorrectionKind = Schemas['ResultCorrectionKind'];
export type ResultCorrection = Schemas['RaceResultCorrection'];

/** A correction to make in a saved result. */
export type MakeCorrection = Schemas['MakeCorrection'];

/** A penalty to give in a saved result. */
export type GivePenalty = Schemas['GivePenalty'];

/** Something that happened during a run; times in seconds. */
export type ResultEvent = Schemas['RaceResultEvent'];
export type ResultEventKind = ResultEvent['kind'];

/** What became of a pass at start/finish. Counted: `started` (timing
 * starts), `lap`, `finished`, `penalty` (on an empty tank, with a penalty);
 * the others are not counted. */
export type PassStatus = NonNullable<ResultEvent['pass']>;

/** Where a car refuels: over the start/finish sensor, over a refuel sensor
 * of its own, or in a refuel zone. */
export type RefuelPlace = NonNullable<ResultEvent['place']>;

/** A saved result in the `slotpilot.result` format, best first. */
export type RaceResult = Schemas['RaceResult'];

/** A lap of a saved run, as the records list it; from `GET /api/records`. */
export type RecordLap = Schemas['RecordLap'];

/** The records of one track profile, each list fastest first. */
export type TrackRecords = Schemas['TrackRecords'];

/** The run under way as a result so far, from `GET /api/run`. */
export type LiveRun = Schemas['LiveRun'];

/** A result as the list shows it. */
export type ResultSummary = Schemas['ResultSummary'];
export type SavedResult = Schemas['SavedResult'];

/** Where a result downloads as a file. */
export function resultExportUrl(id: number, format: 'json' | 'csv'): string {
  return `/api/results/${id}/export.${format}`;
}

/** Where a saved result's event log downloads as CSV. */
export function resultEventsUrl(id: number): string {
  return `/api/results/${id}/events.csv`;
}

/** Where a saved result's sector times and top speeds download as CSV,
 * one row per lap. */
export function resultTimingUrl(id: number): string {
  return `/api/results/${id}/timing.csv`;
}

/** Where administrators download a backup of the whole data folder. */
export const BACKUP_URL = '/api/backup';

/** What restoring a backup reports. */
export interface Restored {
  /** The backup of what was there before, in the service's data folder. */
  safety_backup: string;
  /** When the restored backup was made, and by which version. */
  created_at: string;
  app_version: string;
}

/** Where drivers or cars are exported: JSON (drivers with photos), or
 * CSV. */
export function rosterExportUrl(kind: RosterKind, format: 'json' | 'csv'): string {
  return `/api/${kind}/export.${format}`;
}

/** How a roster import went. */
export interface ImportCounts {
  created: number;
  replaced: number;
  skipped: number;
}

/** A refused request; `network` if the service could not be reached. */
export class ApiError extends Error {
  readonly code: ApiErrorCode | 'network';
  /** With `too_many_attempts`: seconds until the next try. */
  readonly retryAfterS: number | undefined;

  constructor(code: ApiErrorCode | 'network', retryAfterS?: number) {
    super(code);
    this.code = code;
    this.retryAfterS = retryAfterS;
  }
}

type Fetch = (url: string, init: RequestInit) => Promise<Response>;

export class Api {
  #fetch: Fetch;

  constructor(fetchFn: Fetch = (url, init) => fetch(url, init)) {
    this.#fetch = fetchFn;
  }

  me(): Promise<Me> {
    return this.#request('GET', '/api/me');
  }

  /** Creates the first administrator and logs them in. */
  setup(name: string, password: string): Promise<Me> {
    return this.#request('POST', '/api/setup', { name, password } satisfies Schemas['Credentials']);
  }

  login(name: string, password: string): Promise<Me> {
    return this.#request('POST', '/api/login', { name, password } satisfies Schemas['Credentials']);
  }

  logout(): Promise<void> {
    return this.#request('POST', '/api/logout');
  }

  changePassword(current: string, next: string): Promise<void> {
    return this.#request('PUT', '/api/me/password', {
      current_password: current,
      new_password: next,
    } satisfies Schemas['PasswordChange']);
  }

  users(): Promise<User[]> {
    return this.#request('GET', '/api/users');
  }

  createUser(name: string, password: string, role: Role): Promise<User> {
    return this.#request('POST', '/api/users', {
      name,
      password,
      role,
    } satisfies Schemas['NewUser']);
  }

  deleteUser(id: number): Promise<void> {
    return this.#request('DELETE', `/api/users/${id}`);
  }

  setRole(id: number, role: Role): Promise<User> {
    return this.#request('PUT', `/api/users/${id}/role`, { role } satisfies Schemas['RoleChange']);
  }

  drivers(): Promise<Driver[]> {
    return this.#request('GET', '/api/drivers');
  }

  createDriver(driver: DriverInput): Promise<Driver> {
    return this.#request('POST', '/api/drivers', driver);
  }

  updateDriver(id: number, driver: DriverInput): Promise<Driver> {
    return this.#request('PUT', `/api/drivers/${id}`, driver);
  }

  deleteDriver(id: number): Promise<void> {
    return this.#request('DELETE', `/api/drivers/${id}`);
  }

  /** Replaces the driver's photo with `photo` (JPEG, PNG or WebP). */
  uploadPhoto(id: number, photo: Blob): Promise<Driver> {
    return this.#send('PUT', `/api/drivers/${id}/photo`, {
      headers: { 'Content-Type': photo.type || 'application/octet-stream' },
      body: photo,
    });
  }

  deletePhoto(id: number): Promise<void> {
    return this.#request('DELETE', `/api/drivers/${id}/photo`);
  }

  teams(): Promise<Team[]> {
    return this.#request('GET', '/api/teams');
  }

  createTeam(team: TeamInput): Promise<Team> {
    return this.#request('POST', '/api/teams', team);
  }

  updateTeam(id: number, team: TeamInput): Promise<Team> {
    return this.#request('PUT', `/api/teams/${id}`, team);
  }

  deleteTeam(id: number): Promise<void> {
    return this.#request('DELETE', `/api/teams/${id}`);
  }

  cars(): Promise<Car[]> {
    return this.#request('GET', '/api/cars');
  }

  createCar(car: CarInput): Promise<Car> {
    return this.#request('POST', '/api/cars', car);
  }

  updateCar(id: number, car: CarInput): Promise<Car> {
    return this.#request('PUT', `/api/cars/${id}`, car);
  }

  deleteCar(id: number): Promise<void> {
    return this.#request('DELETE', `/api/cars/${id}`);
  }

  /** Adds the drivers of a drivers file, or the cars of a cars file;
   * clashing names in `replace` are replaced, other clashes skipped. */
  importRoster(kind: RosterKind, file: unknown, replace: string[]): Promise<ImportCounts> {
    return this.#request('POST', `/api/${kind}/import`, { file, replace });
  }

  /** Imports a profile file under `id`; without `replace`, an existing id
   * is refused with `profile_exists`. */
  importProfile(
    kind: 'tracks' | 'races',
    id: string,
    profile: unknown,
    replace: boolean,
  ): Promise<Profile<TrackFile | RaceFile>> {
    return this.#request('POST', `/api/${kind}/import`, { id, profile, replace });
  }

  /** Replaces everything with the backup `file` (administrators, in setup
   * only). The login may end with it. */
  restoreBackup(file: Blob): Promise<Restored> {
    return this.#send('POST', '/api/backup/restore', {
      headers: { 'Content-Type': 'application/zip' },
      body: file,
    });
  }

  /** Every usable track profile, sorted by name. */
  tracks(): Promise<Profile<TrackFile>[]> {
    return this.#request('GET', '/api/tracks');
  }

  track(id: string): Promise<Profile<TrackFile>> {
    return this.#request('GET', `/api/tracks/${encodeURIComponent(id)}`);
  }

  /** Creates a track profile (administrators only); its id comes from the name. */
  createTrack(track: TrackFile): Promise<Profile<TrackFile>> {
    return this.#request('POST', '/api/tracks', track);
  }

  updateTrack(id: string, track: TrackFile): Promise<Profile<TrackFile>> {
    return this.#request('PUT', `/api/tracks/${encodeURIComponent(id)}`, track);
  }

  deleteTrack(id: string): Promise<void> {
    return this.#request('DELETE', `/api/tracks/${encodeURIComponent(id)}`);
  }

  /** Every usable race profile, sorted by name. */
  races(): Promise<Profile<RaceFile>[]> {
    return this.#request('GET', '/api/races');
  }

  race(id: string): Promise<Profile<RaceFile>> {
    return this.#request('GET', `/api/races/${encodeURIComponent(id)}`);
  }

  /** Creates a race profile; its id comes from the name. */
  createRace(race: RaceFile): Promise<Profile<RaceFile>> {
    return this.#request('POST', '/api/races', race);
  }

  updateRace(id: string, race: RaceFile): Promise<Profile<RaceFile>> {
    return this.#request('PUT', `/api/races/${encodeURIComponent(id)}`, race);
  }

  deleteRace(id: string): Promise<void> {
    return this.#request('DELETE', `/api/races/${encodeURIComponent(id)}`);
  }

  /** Every preset, sorted by name (race control and administrators). */
  presets(): Promise<Preset[]> {
    return this.#request('GET', '/api/presets');
  }

  /** One preset; needs no login, for displays. */
  preset(slug: string): Promise<Preset> {
    return this.#request('GET', `/api/presets/${encodeURIComponent(slug)}`);
  }

  /** Saves a new preset; its slug comes from the name. */
  createPreset(name: string, settings: Record<string, unknown>): Promise<Preset> {
    return this.#request('POST', '/api/presets', { name, settings });
  }

  /** Changes name and settings; the slug, and so the link, stays. */
  updatePreset(slug: string, name: string, settings: Record<string, unknown>): Promise<Preset> {
    return this.#request('PUT', `/api/presets/${encodeURIComponent(slug)}`, { name, settings });
  }

  deletePreset(slug: string): Promise<void> {
    return this.#request('DELETE', `/api/presets/${encodeURIComponent(slug)}`);
  }

  /** Every saved result, newest first; needs no login. */
  results(): Promise<ResultSummary[]> {
    return this.#request('GET', '/api/results');
  }

  /** The lap records of every track profile, by its name; needs no login. */
  records(): Promise<TrackRecords[]> {
    return this.#request('GET', '/api/records');
  }

  /** One result with every lap time; needs no login. */
  result(id: number): Promise<SavedResult> {
    return this.#request('GET', `/api/results/${id}`);
  }

  /** The run under way with every lap time and its race events; needs no
   * login. Fails with `no_run` in setup. */
  run(): Promise<LiveRun> {
    return this.#request('GET', '/api/run');
  }

  /** Race control and administrators only. */
  deleteResult(id: number): Promise<void> {
    return this.#request('DELETE', `/api/results/${id}`);
  }

  /** Gives a penalty in saved result `id`, which is classified again; not
   * for the run race control still holds (`run_under_way`). Race control
   * and administrators only. */
  givePenalty(id: number, penalty: GivePenalty): Promise<SavedResult> {
    return this.#request('POST', `/api/results/${id}/penalties`, penalty);
  }

  /** Takes penalty `penalty` of saved result `id` back. */
  revokePenalty(id: number, penalty: number): Promise<SavedResult> {
    return this.#request('DELETE', `/api/results/${id}/penalties/${penalty}`);
  }

  /** Corrects the laps of an entry of saved result `id`, which is
   * classified again; not for the run race control still holds. */
  correct(id: number, correction: MakeCorrection): Promise<SavedResult> {
    return this.#request('POST', `/api/results/${id}/corrections`, correction);
  }

  /** Takes correction `correction` of saved result `id` back; only the
   * latest of its entry. */
  revokeCorrection(id: number, correction: number): Promise<SavedResult> {
    return this.#request('DELETE', `/api/results/${id}/corrections/${correction}`);
  }

  /** The service's version and source; needs no login. */
  about(): Promise<About> {
    return this.#request('GET', '/api/about');
  }

  /** The licences of the crates the service is linked with; needs no
   * login. */
  async serviceLicenses(): Promise<LicenseEntry[]> {
    return licenseEntries(await this.#request('GET', '/api/about/licenses'));
  }

  /** The licences of what the browser UI bundles, written next to it when
   * it was built; none if the UI was not built (as in development). */
  async uiLicenses(): Promise<LicenseEntry[]> {
    return licenseEntries(await this.#request('GET', '/licenses.json').catch(() => null));
  }

  /** The voices that can speak now; needs no login. */
  async voices(): Promise<Voice[]> {
    const reply: { voices: Voice[] } = await this.#request('GET', '/api/speech/voices');
    return reply.voices;
  }

  /** The service's speech of `text` as a WAV file, for testing; `voice`
   * `null`: the language's default. */
  async speak(language: string, voice: string | null, text: string): Promise<Blob> {
    const params = new URLSearchParams({ lang: language });
    if (voice !== null) params.set('voice', voice);
    params.set('text', text);
    let response: Response;
    try {
      response = await this.#fetch(`/api/speech?${params}`, {
        method: 'GET',
        credentials: 'same-origin',
      });
    } catch {
      throw new ApiError('network');
    }
    if (response.ok) return response.blob();
    const refusal = (await response.json().catch(() => null)) as { error?: unknown } | null;
    const code = refusal?.error;
    throw new ApiError(
      typeof code === 'string' && errorCodes.includes(code) ? (code as ApiErrorCode) : 'internal',
    );
  }

  /** How much the speech cache holds (administrators). */
  speechCache(): Promise<SpeechCache> {
    return this.#request('GET', '/api/settings/speech/cache');
  }

  /** Throws the speech cache away (administrators). */
  clearSpeechCache(): Promise<void> {
    return this.#request('DELETE', '/api/settings/speech/cache');
  }

  /** The announcements the service prepares ahead (race control). */
  prepareSpeech(items: PrepareItem[]): Promise<void> {
    return this.#request('PUT', '/api/speech/prepare', { items });
  }

  /** The voices of the Piper catalogue on the internet (administrators). */
  async voiceCatalog(): Promise<CatalogVoice[]> {
    const reply: { voices: CatalogVoice[] } = await this.#request(
      'GET',
      '/api/settings/speech/catalog',
    );
    return reply.voices;
  }

  /** The installed Piper voices and the download under way or the last one. */
  installedVoices(): Promise<InstalledVoices> {
    return this.#request('GET', '/api/settings/speech/installed');
  }

  /** Starts downloading a voice of the catalogue in the service. */
  downloadVoice(id: string): Promise<VoiceDownload> {
    return this.#request('POST', `/api/settings/speech/voices/${encodeURIComponent(id)}/download`);
  }

  /** Installs a Piper model (`.onnx`) with its config (`.onnx.json`). */
  uploadVoice(model: File, config: File): Promise<InstalledVoice> {
    const form = new FormData();
    form.append('model', model, model.name);
    form.append('config', config, config.name);
    return this.#send('POST', '/api/settings/speech/voices/upload', { body: form });
  }

  /** Removes an installed Piper voice. */
  deleteVoice(id: string): Promise<void> {
    return this.#request('DELETE', `/api/settings/speech/voices/${encodeURIComponent(id)}`);
  }

  /** The service settings (administrators only). */
  settings(): Promise<Settings> {
    return this.#request('GET', '/api/settings');
  }

  /** Changes the service settings (administrators only). */
  setSettings(settings: Settings): Promise<Settings> {
    return this.#request('PUT', '/api/settings', settings);
  }

  /** What opens in a browser after the service starts (administrators
   * only). */
  browserSettings(): Promise<BrowserSettings> {
    return this.#request('GET', '/api/settings/browser');
  }

  setBrowserSettings(settings: BrowserSettings): Promise<BrowserSettings> {
    return this.#request('PUT', '/api/settings/browser', settings);
  }

  /** What the displays speak and with which voice (administrators only). */
  speechSettings(): Promise<SpeechSettingsReply> {
    return this.#request('GET', '/api/settings/speech');
  }

  setSpeechSettings(settings: SpeechChoice): Promise<SpeechSettingsReply> {
    return this.#request('PUT', '/api/settings/speech', settings);
  }

  /** Sets another user's password (administrators only); their sessions end. */
  setPassword(id: number, password: string): Promise<void> {
    return this.#request('PUT', `/api/users/${id}/password`, {
      password,
    } satisfies Schemas['PasswordSet']);
  }

  trackDiagnostics(): Promise<TrackDiagnostics> {
    return this.#request('GET', '/api/diagnostics/track');
  }

  /** Switches measuring how long passes take to show on or off.
   * Administrators only. */
  switchLatency(on: boolean): Promise<void> {
    return this.#request('PUT', '/api/diagnostics/latency', { on });
  }

  /** Forgets how long passes took to show. Administrators only. */
  clearLatency(): Promise<void> {
    return this.#request('DELETE', '/api/diagnostics/latency');
  }

  /** Switches a lane's relay (`lane` counting from 0) to test the wiring;
   * in setup only. */
  testLanePower(lane: number, on: boolean): Promise<TrackDiagnostics> {
    return this.#request('POST', '/api/diagnostics/track/power', { lane, on });
  }

  /** The serial ports of the service machine. */
  serialPorts(): Promise<string[]> {
    return this.#request('GET', '/api/diagnostics/ports');
  }

  /** The OSRP devices found on the network so far; the first call starts
   * looking, so ask again a moment later. */
  osrpDevices(): Promise<OsrpDevice[]> {
    return this.#request('GET', '/api/diagnostics/osrp');
  }

  /** The pins a device named when it was last connected, by its uid or
   * as the device a track profile connected to last; `null` if unknown. */
  knownPins(query: { track: string } | { device: string }): Promise<KnownPins | null> {
    return this.#request('GET', `/api/diagnostics/pins?${new URLSearchParams(query)}`);
  }

  /** How the connector test stands, with the log from `after` on. */
  connectorTest(after: number): Promise<ConnectorTestStatus> {
    return this.#request('GET', `/api/diagnostics/connector?after=${after}`);
  }

  /** Starts a connector test; in setup only. */
  startConnectorTest(spec: ConnectorTestSpec): Promise<void> {
    return this.#request('POST', '/api/diagnostics/connector', spec);
  }

  stopConnectorTest(): Promise<void> {
    return this.#request('DELETE', '/api/diagnostics/connector');
  }

  /** Whether the test logs raw bytes from now on. */
  connectorTestRaw(on: boolean): Promise<void> {
    return this.#request('PUT', '/api/diagnostics/connector/raw', { on });
  }

  /** Sets every output of the controller under test (`null`: hands them
   * back). */
  connectorTestOutputs(outputs: boolean[] | null): Promise<void> {
    return this.#request('PUT', '/api/diagnostics/connector/outputs', { outputs });
  }

  /** Presses something on the simulator under test (`lane` from 0). */
  connectorTestSim(action: 'pass' | 'leave' | 'chaos', lane: number): Promise<void> {
    return this.#request('POST', '/api/diagnostics/connector/sim', { action, lane });
  }

  #request<T>(method: string, url: string, body?: unknown): Promise<T> {
    return this.#send(
      method,
      url,
      body === undefined
        ? {}
        : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) },
    );
  }

  async #send<T>(method: string, url: string, extra: RequestInit): Promise<T> {
    // The session cookie goes along on its own: same origin.
    const init: RequestInit = { method, ...extra, credentials: 'same-origin' };
    let response: Response;
    try {
      response = await this.#fetch(url, init);
    } catch {
      throw new ApiError('network');
    }
    if (response.ok) {
      return (response.status === 204 ? undefined : await response.json()) as T;
    }
    const refusal = (await response.json().catch(() => null)) as {
      error?: unknown;
      retry_after_s?: unknown;
    } | null;
    const code = refusal?.error;
    const retry = refusal?.retry_after_s;
    throw new ApiError(
      typeof code === 'string' && errorCodes.includes(code) ? (code as ApiErrorCode) : 'internal',
      typeof retry === 'number' ? retry : undefined,
    );
  }
}

/** The text that explains a failed request, in the UI language. */
export function apiErrorText(
  error: unknown,
  t: (key: MessageKey, params?: Params) => string,
): string {
  const code = error instanceof ApiError ? error.code : 'internal';
  return t(`api_error.${code}`, {
    seconds: error instanceof ApiError ? (error.retryAfterS ?? 1) : 1,
    min: MIN_PASSWORD_CHARS,
    min_h: MIN_SESSION_LIFETIME_H,
    max_h: MAX_SESSION_LIFETIME_H,
  });
}

/** The text of a failed request for a page to show; a login no longer
 * valid also calls `onloginchange`, so the app can ask to log in again. */
export function failureText(
  error: unknown,
  t: (key: MessageKey, params?: Params) => string,
  onloginchange: () => void,
): string {
  if (error instanceof ApiError && error.code === 'unauthorized') onloginchange();
  return apiErrorText(error, t);
}
