// The JSON HTTP API of the SlotPilot service: a method per request the UI
// makes. The types of what goes over the wire come from the service's
// OpenAPI specification (`api-types.ts`, made by `pnpm gen:api` from
// schemas/openapi.json); the names here are aliases of them, kept for the
// rest of the UI.

import { licenseEntries, type LicenseEntry } from './about';
import type { components } from './api-types';
import type { LayoutFile } from './blockLayouts/format';
import type { MessageKey, Params } from './i18n';
import type { Profile, RaceFile, TrackFile } from './profiles';
import type { RosterKind } from './transfer';

/** The components of the service's OpenAPI specification
 * (`schemas/openapi.json`), as `pnpm gen:api` made them into types. */
type Schemas = components['schemas'];

export type Role = Schemas['Role'];

/** The kinds of controller a track profile, the connector test or the OSRP
 * devices page can name. */
export type ControllerKind = Schemas['ControllerKind'];

/** How an OSRP device is reached. */
export type Transport = Schemas['Transport'];

export const roles: readonly Role[] = ['admin', 'race_control'];

/** The shortest password the service accepts. */
export const MIN_PASSWORD_CHARS = 8;

export type User = Schemas['User'];

/** An API token for programs, without its secret. */
export type ApiToken = Schemas['ApiToken'];

/** A new API token with its secret, shown only once. */
export type NewApiToken = Schemas['NewApiToken'];

/** How long a login may be set to last, in hours: 1 hour to 30 days. */
export const MIN_SESSION_LIFETIME_H = 1;
export const MAX_SESSION_LIFETIME_H = 30 * 24;

/** Service settings that administrators change: how long a new login
 * lasts, in hours, and whether race control is open to everyone without a
 * login. The UI always sends both. */
export type Settings = Required<Schemas['LoginSettings']>;

/** What the service opens in a browser on its machine after the start:
 * every target once, in order; an empty list opens nothing. */
export type BrowserSettings = Schemas['BrowserSettings'];
/** A page that opens after the start: the start page, or a preset by its
 * slug. */
export type BrowserTarget = Schemas['BrowserTarget'];
/** How saved results are worked out when shown. */
export type ResultSettings = Schemas['ResultSettings'];
/** Where the logos of printouts are served, each with a version, or
 * `null`: the logo for printouts (`logo`) and that of the chosen track
 * profile (`track_logo`, as the snapshot's `track.logo`). */
export type PrintSettings = Schemas['PrintSettings'];

/** Where anyone reads the logo for printouts; `version` (from
 * `PrintSettings.logo`) makes the address change with the file. */
export function printLogoUrl(version?: string): string {
  const url = '/api/print-logo';
  return version === undefined ? url : `${url}?v=${encodeURIComponent(version)}`;
}
/** The range of the threshold for outliers of the consistency rating, in
 * percent slower than the driver's median lap. */
export const MIN_OUTLIER_PERCENT = 1;
export const MAX_OUTLIER_PERCENT = 1000;

/** The address displays and phones reach the service at, for links and QR
 * codes: fixed by administrators, or worked out by the service (`null`
 * with the reason if it found none). */
export type DisplayAddress = Schemas['DisplayAddress'];

/** Why the service found no address other devices reach it at. */
export type NoDisplayAddress = Schemas['NoDisplayAddress'];

/** The address for displays as administrators set it (`fixed`, `null`:
 * worked out), with the one the service works out right now. */
export type DisplayAddressSettings = Schemas['DisplayAddressSettings'];

/** The address for displays to keep; `null`: worked out by the service.
 * The UI always sends it. */
export type DisplayAddressInput = Required<Schemas['DisplayAddressInput']>;

/** What the displays speak (see `SpeechSettings` of the protocol); `voices`:
 * the voice of each language by its code, a language left out has the
 * default voice. */
export type SpeechChoice = Schemas['SpeechSettingsInput'];

/** The speech settings as the service has them, with the engines it found. */
export type SpeechSettingsReply = Schemas['SpeechSettings'];

/** Where this browser stands; `setup`: no user exists yet, create the
 * first administrator. */
export type Me = Schemas['Me'];

type ApiErrorCode = Schemas['ErrorCode'];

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
  login_only: true,
  invalid_expiry: true,
  unknown_token: true,
  invalid_origin: true,
  invalid_display_address: true,
  unknown_driver: true,
  unknown_car: true,
  unknown_team: true,
  driver_twice: true,
  empty_name: true,
  invalid_short_name: true,
  invalid_scale: true,
  unsupported_photo: true,
  invalid_svg: true,
  photo_too_large: true,
  unsupported_melody: true,
  melody_too_large: true,
  unknown_slide_image: true,
  too_many_slide_images: true,
  invalid_slideshow: true,
  unknown_profile: true,
  invalid_profile: true,
  profile_in_use: true,
  last_profile: true,
  name_too_long: true,
  unknown_preset: true,
  unknown_voice: true,
  unknown_result: true,
  nothing_to_replay: true,
  unknown_series: true,
  unknown_round: true,
  unknown_scheme: true,
  series_closed: true,
  not_countable: true,
  wrong_entrants: true,
  invalid_scheme: true,
  invalid_series: true,
  unknown_evening: true,
  unknown_evening_template: true,
  unknown_section: true,
  evening_open: true,
  evening_finished: true,
  evening_run_under_way: true,
  invalid_evening: true,
  invalid_result_file: true,
  no_run: true,
  text_too_long: true,
  speech_unavailable: true,
  speech_busy: true,
  not_in_setup: true,
  not_connected: true,
  not_allowed: true,
  no_profiles: true,
  no_entrants: true,
  not_simulated: true,
  chaos_switch_on: true,
  invalid: true,
  websocket_only: true,
  unknown_lane: true,
  no_relay: true,
  test_running: true,
  test_not_running: true,
  unsupported: true,
  unknown_setting: true,
  invalid_setting_value: true,
  invalid_device_name: true,
  serial_only: true,
  device_refused: true,
  update_running: true,
  old_firmware: true,
  foreign_configuration: true,
  profile_device: true,
  no_osrp_device: true,
  wrong_board: true,
  old_osrp_image: true,
  firmware_on_trial: true,
  not_update_image: true,
  image_too_large: true,
  invalid_backup: true,
  backup_too_new: true,
  backup_too_large: true,
  invalid_backup_settings: true,
  unknown_backup: true,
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
  shutting_down: true,
  signup_closed: true,
  too_many_signups: true,
  invalid_signup: true,
  unknown_signup: true,
  signup_decided: true,
  invalid_wifi: true,
  invalid_signup_hours: true,
  no_wifi: true,
  extension_exists: true,
  extension_invalid: true,
  extension_kind_unsupported: true,
  unknown_extension: true,
  builtin_theme: true,
  unknown_theme: true,
  theme_unusable: true,
  theme_invalid: true,
  unknown_certificate_design: true,
  certificate_design_invalid: true,
  certificate_design_unusable: true,
  unknown_layout: true,
  layout_invalid: true,
  layout_unusable: true,
  unknown_plugin: true,
  plugin_unusable: true,
  plugin_settings_invalid: true,
  extension_not_switchable: true,
  extension_read_only: true,
  extension_last_part: true,
  too_large: true,
  not_found: true,
  method_not_allowed: true,
  internal: true,
};

const errorCodes: readonly string[] = Object.keys(knownCodes);

/** The handbook's page of errors: a refusal is a problem whose `type` is
 * this address, `#` and the code. */
export const ERRORS_URL = 'https://element54.github.io/slotpilot/latest/reference/errors.html';

/** The code of a refusal's body, a problem: the part of its `type` after
 * `#`. A `type` of another address, a code the UI does not know or no
 * problem at all reads as `internal`. */
export function problemCode(body: unknown): ApiErrorCode {
  const type = (body as { type?: unknown } | null)?.type;
  const prefix = `${ERRORS_URL}#`;
  if (typeof type !== 'string' || !type.startsWith(prefix)) return 'internal';
  const code = type.slice(prefix.length);
  return errorCodes.includes(code) ? (code as ApiErrorCode) : 'internal';
}

/** An OSRP device found on the network. */
export type OsrpDevice = Schemas['OsrpDevice'];
export type BleSearch = Schemas['BleSearch'];
export type BleDevice = Schemas['BleDevice'];
/** A serial port of the service machine, with what its USB descriptors
 * say. */
export type SerialPort = Schemas['SerialPort'];
export type ServiceHost = Schemas['ServiceHost'];
export type UsbDevice = Schemas['UsbDevice'];

/** A track profile's `controller`: the kind of controller and how it is
 * reached. */
export type TrackController = Schemas['TrackProfileController'];

/** The connector to test: the connection as a track profile's device names
 * it, optionally the profile's device it is, and `lanes` with the simulator
 * only. */
export type ConnectorTestSpec = Schemas['ConnectorTestStart'];

/** A log entry with its `seq` and the host time since the test started
 * (`since_start_ms`, for reading the log only). */
export type ConnectorLogEntry = Schemas['LogEntry'];

/** The pins of a device as last seen; `seen_at_s`: when it was connected
 * last, in seconds since the Unix epoch. */
export type KnownPins = Schemas['KnownPinsDto'];

/** How the connector test stands; `next` is the `seq` to ask for next. */
export type ConnectorTestStatus = Schemas['TestStatus'];

/** What the page for testing the track profile shows. */
export type TrackDiagnostics = Schemas['Diagnostics'];
/** A device of the track profile on that page; only a connected one has a
 * clock, levels and information. */
export type DeviceDiagnostics = Schemas['DeviceDiagnosticsDto'];

/** A lamp of a start light by its place (`red_1`, `green`, `amber_3`, …):
 * one lit alone for a test, or one a light at the track has wired. */
export type Lamp = Schemas['Lamp'];

/** The controller of the chosen track profile and its OSRP device, as the
 * controller page shows them. */
export type ControllerPage = Schemas['ControllerPage'];
export type ControllerDevice = Schemas['ControllerDevice'];
export type FoundDevice = Schemas['FoundDevice'];
/** A setting of an OSRP device, as the device describes it. */
export type ControllerSetting = Schemas['ControllerSetting'];
/** What a firmware image is, held against the connected device. */
export type FirmwareCheck = Schemas['FirmwareCheck'];
/** How the firmware update stands. */
export type FirmwareUpdate = Schemas['FirmwareUpdate'];

/** A display's measurements summed up, in ms. */
export type DisplayLatency = Schemas['DisplayLatency'];

/** The largest photo the service takes, in bytes. */
export const MAX_PHOTO_BYTES = 25 * 1024 * 1024;

/** A driver as its form edits it. The service takes `spoken_name` (and
 * the fields of cars and teams below) missing too; the UI always sends
 * them all. */
export type DriverInput = Required<Schemas['DriverInput']>;

/** A driver; `photo` is where the photo is served, `null` without one. */
export type Driver = Schemas['Driver'];

/** A team as its form edits it; `members` are driver ids in the order
 * they usually drive. */
export type TeamInput = Required<Schemas['TeamInput']>;
export type Team = Schemas['Team'];

export type CarInput = Required<Schemas['CarInput']>;
export type Car = Schemas['Car'];
export type SignupDesk = Schemas['SignupDesk'];
export type Signup = Schemas['Signup'];
export type SignupOverview = Schemas['SignupOverview'];
export type SignupCar = Schemas['SignupCar'];
export type SignupInput = Schemas['SignupInput'];
export type SignupForm = Schemas['SignupForm'];
export type SignupCarChoice = Schemas['SignupCarChoice'];
export type SignedUp = Schemas['SignedUp'];
export type GuestSignup = Schemas['GuestSignup'];
export type Wifi = Schemas['Wifi'];
export type SignupDecision = Schemas['SignupDecision'];

/** A saved race view: `settings` as `presetSettings` in views/route.ts
 * writes them. */
export type Preset = Schemas['Preset'];

/** The sample race built into the service, which a display replays for
 * itself as result 0 (`replay=0`), and its scenes with where its replay
 * shows them. */
export type PreviewSample = Schemas['PreviewSample'];
export type PreviewScene = Schemas['PreviewScene'];

/** A voice of the service's speech output; `language` `null`: every
 * language. */
export type Voice = Schemas['Voice'];

/** An announcement for the service to prepare ahead; `voice` `null`: the
 * language's default voice. */
export type PrepareItem = Schemas['PrepareItem'];

/** How much the speech cache holds, and how far the preparation got. */
export type SpeechCache = Schemas['SpeechCache'];

/** A Piper voice of the catalogue on the internet. */
export type CatalogVoice = Schemas['CatalogVoice'];

/** A Piper voice in the service's voices folder. */
export type InstalledVoice = Schemas['InstalledVoice'];

/** The voice download under way or the last one; `error`: the server was
 * not reached, the file is not what the catalogue says, or it could not be
 * written. */
export type VoiceDownload = Schemas['DownloadStatus'];

export type InstalledVoices = Schemas['InstalledVoices'];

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

/** Who gave a command: a user, or a program with an API token. */
export type CommandGiver = Schemas['CommandGiver'];
export type CommandRun = Schemas['CommandRun'];
export type LoggedCommand = Schemas['LoggedCommand'];
/** An entry of the log of race control's commands. */
export type CommandLogEntry = Schemas['CommandLogEntry'];
export type CommandLogPage = Schemas['CommandLogPage'];

/** The longest the log of commands is kept, in days, short of forever. */
export const MAX_KEEP_DAYS = 3650;

/** What became of a pass at start/finish. Counted: `started` (timing
 * starts), `lap`, `finished`, `penalty` (on an empty tank, with a penalty);
 * the others are not counted. */
export type PassStatus = NonNullable<ResultEvent['pass']>;

/** A saved result in the `slotpilot.result` format, best first. */
export type RaceResult = Schemas['RaceResult'];

/** A lap of a saved run, as the records list it; from `GET /api/records`. */
export type RecordLap = Schemas['RecordLap'];

/** The records of one track profile, each list fastest first. */
export type TrackRecords = Schemas['TrackRecords'];

/** The laps the race views' ghost drives against on a track: the track
 * record and each driver's best lap, with their sector times; from
 * `GET /api/records/ghosts`. */
export type GhostLaps = Schemas['GhostLaps'];
export type GhostLap = Schemas['GhostLap'];

/** What the slide show of idle race views shows, with its settings and own
 * images; from `GET /api/slideshow`. */
export type Slideshow = Schemas['Slideshow'];
/** Which slides the slide show shows in which order, and its times. */
export type SlideshowSettings = Schemas['SlideshowSettings'];
export type SlideKind = Schemas['SlideKind'];
export type SlideChoice = Schemas['SlideChoice'];
export type SlideImage = Schemas['SlideImage'];
/** The guests' sign-up as the slide show has it: the key of the opening
 * and the Wi-Fi's name, while it is open and its slide is on. */
export type SignupSlide = Schemas['SignupSlide'];
/** What the QR codes of the guests' sign-up carry while it is open, for
 * displays: the key of the opening and the Wi-Fi's name, whatever the
 * slide show's settings; from `GET /api/signup/codes`. */
export type SignupCodes = Schemas['SignupCodes'];
/** One of the latest races, with its podium and best lap. */
export type RecentResult = Schemas['RecentResult'];
export type PodiumPlace = Schemas['PodiumPlace'];
/** Who leads the statistics in what. */
export type Highlight = Schemas['Highlight'];
export type SlideSeries = Schemas['SlideSeries'];

/** The key figures of every driver, car and saved team, from
 * `GET /api/statistics`. */
export type StatisticsOverview = Schemas['StatisticsOverview'];
export type StatisticsFigures = Schemas['StatisticsFigures'];
export type StatisticsDriverRow = Schemas['StatisticsDriverRow'];
export type StatisticsCarRow = Schemas['StatisticsCarRow'];
export type StatisticsTeamRow = Schemas['StatisticsTeamRow'];
export type StatisticsBestLap = Schemas['StatisticsBestLap'];
/** The best lap of a run on one lane. */
export type StatisticsLapPoint = Schemas['StatisticsLapPoint'];
/** How evenly a driver lapped in a run. */
export type StatisticsSpreadPoint = Schemas['StatisticsSpreadPoint'];
export type DriverStatistics = Schemas['DriverStatistics'];
export type CarStatistics = Schemas['CarStatistics'];
export type TeamStatistics = Schemas['TeamStatistics'];
export type Duel = Schemas['Duel'];

/** Which saved results the statistics count: runs started from `from` and
 * before `to` (instants in UTC, `2026-01-01T00:00:00Z`) on track profile
 * `track`; each open when left out. */
export interface StatisticsRange {
  from?: string;
  to?: string;
  track?: string;
  /** A series' id: only the results assigned to its rounds. */
  series?: number;
}

/** `range` and `more` as the query of an address, with its `?`; empty for
 * nothing. */
function rangeQuery(range: StatisticsRange, more: Record<string, string> = {}): string {
  const query = new URLSearchParams(more);
  if (range.from !== undefined) query.set('from', range.from);
  if (range.to !== undefined) query.set('to', range.to);
  if (range.track !== undefined) query.set('track', range.track);
  if (range.series !== undefined) query.set('series', String(range.series));
  const text = query.toString();
  return text === '' ? '' : `?${text}`;
}

/** Race series: rules, rounds, the table worked out from the results
 * assigned, points schemes, and importing a result of another
 * installation. */
export type Series = Schemas['Series'];
export type SeriesInput = Schemas['SeriesInput'];
export type SeriesKind = Schemas['SeriesKind'];
export type TieBreak = Schemas['TieBreak'];
export type SeriesRound = Schemas['SeriesRound'];
export type SeriesRoundInput = Schemas['SeriesRoundInput'];
export type SeriesDetail = Schemas['SeriesDetail'];
export type SeriesTable = Schemas['SeriesTable'];
export type SeriesRow = Schemas['SeriesRow'];
export type SeriesCell = Schemas['SeriesCell'];
export type SeriesResult = Schemas['SeriesResult'];
export type SeriesChoice = Schemas['SeriesChoice'];
export type PointsScheme = Schemas['PointsScheme'];
export type PointsSchemes = Schemas['PointsSchemes'];
export type SchemeTemplate = Schemas['SchemeTemplate'];
export type RoundSlot = Schemas['RoundSlot'];
export type ImportPreview = Schemas['ImportPreview'];
export type ImportDriver = Schemas['ImportDriver'];
export type ImportDriverChoice = Schemas['ImportDriverChoice'];
export type SeriesImported = Schemas['SeriesImported'];

/** Race evenings: templates of their sections, the evenings with where
 * each stands, and the overview worked out from their results. */
export type SectionKind = Schemas['SectionKind'];
export type EveningSectionStatus = Schemas['EveningSectionStatus'];
export type EveningTemplate = Schemas['EveningTemplate'];
export type EveningTemplateInput = Schemas['EveningTemplateInput'];
export type EveningTemplateSection = Schemas['EveningTemplateSection'];
export type Evening = Schemas['Evening'];
export type EveningSection = Schemas['EveningSection'];
export type EveningDetail = Schemas['EveningDetail'];
export type EveningOverview = Schemas['EveningOverview'];
export type EveningRow = Schemas['EveningRow'];
export type EveningCell = Schemas['EveningCell'];

/** Where an evening's overview downloads as JSON or CSV; needs no login. */
export function eveningExportUrl(id: number, format: 'json' | 'csv'): string {
  return `/api/evenings/${id}/export.${format}`;
}

/** Where a series' table downloads as JSON or CSV; needs no login. */
export function seriesExportUrl(id: number, format: 'json' | 'csv'): string {
  return `/api/series/${id}/export.${format}`;
}

/** The run under way as a result so far, from `GET /api/run`. */
export type LiveRun = Schemas['LiveRun'];

/** A result as the list shows it. */
export type ResultSummary = Schemas['ResultSummary'];
export type SavedResult = Schemas['SavedResult'];
export type RunName = Schemas['RunName'];
/** How evenly an entry of a saved result lapped, in the order of its
 * entries. */
export type EntryConsistency = Schemas['EntryConsistency'];

/** The texts on a result's certificates: event, place, date and the line
 * under the signature. */
export type CertificateTexts = Schemas['CertificateTexts'];

/** How certificates are printed: the design chosen last, the name of a
 * design built into the UI or the id of a design of one's own. Read, it
 * is the design that applies: `classic` for a design of one's own that is
 * gone or has a problem. */
export type CertificateSettings = Schemas['CertificateSettings'];

/** A certificate design of one's own in the list: its page, or its
 * `problem` if it cannot be used. */
export type CertificateDesignSummary = Schemas['CertificateDesignSummary'];
/** A certificate design of one's own as the UI draws it: the design as its
 * manifest holds it (`design`, every default filled in, files as paths in
 * the package) and the address of each file by its path (`files`, `?v=`
 * changes with each file). */
export type CertificateDesignDetail = Schemas['CertificateDesignDetail'];
/** What a certificate design shows: page, paper, background, logo, fonts
 * and fields. */
export type CertificateLayout = Schemas['CertificateLayout'];
/** A field of a certificate design, told apart by `kind`. */
export type CertificateField = Schemas['CertificateField'];
export type CertificateFieldKind = CertificateField['kind'];
export type CertificatePage = Schemas['CertificatePage'];
export type CertificateFont = Schemas['CertificateFont'];
export type CertificateTextStyle = Schemas['CertificateTextStyle'];
export type CertificateFieldFont = Schemas['CertificateFieldFont'];
export type CertificateValuesStyle = Schemas['CertificateValuesStyle'];
export type CertificateBox = Schemas['CertificateBox'];
export type CertificateShadow = Schemas['CertificateShadow'];
export type CertificatePerValue = Schemas['CertificatePerValue'];
/** A certificate design to make: its name, maybe the id of a design of
 * one's own to copy (left out: the starter layout). */
export type NewCertificateDesign = Schemas['NewCertificateDesign'];
/** What a certificate design's name and design become, all at once; a
 * `CertificateDesignDetail` read is taken as it is. */
export type CertificateDesignChange = Schemas['CertificateDesignChange'];

/** A layout, a race view of one's own, in the list: whether it is on, the
 * variants it has, or its `problem` if it cannot be used. */
export type LayoutSummary = Schemas['LayoutSummary'];
/** A layout as the UI draws it: the layout as its manifest holds it
 * (`layout`, every default filled in, images as paths in the package),
 * whether it is on and the address of each image by its path (`files`,
 * `?v=` changes with each image). Its `layout` has the shape of
 * `LayoutFile` in `blockLayouts/format.ts`. */
export type LayoutDetail = Schemas['LayoutDetail'];
export type LayoutVariantName = Schemas['LayoutVariantName'];
/** What displays read to show the race views of packages: the layouts
 * that are on and usable, and the revision `status.views_revision`
 * carries. */
export type ViewPackages = Schemas['ViewPackages'];
/** Whether a part of an extension package is on. */
export type ExtensionEnabled = Schemas['ExtensionEnabled'];
/** Whether the plugins of an extension package are approved to run. */
export type ExtensionApproval = Schemas['ExtensionApproval'];
/** A plugin as administrators see it: whether it is on, whether its
 * package's plugins are approved (it runs only with both), the checksum
 * of its package's files, what its manifest carries (`plugin`, every default filled
 * in; `null` with a `problem`) and the values of its settings an
 * administrator gave (`settings`; a field without one has its default).
 * The forms in it have the shape of `FormDescription` in
 * `form/described.ts`. */
export type Plugin = Schemas['Plugin'];
/** A race view of a plugin, with its `id` among the race views. */
export type PluginViewEntry = Schemas['PluginViewEntry'];
/** A block of a plugin, with its `type` as a layout names it. */
export type PluginBlockEntry = Schemas['PluginBlockEntry'];
/** A plugin as displays get it in `ViewPackages.plugins`: its views and
 * blocks, where its files are served (`base`, by the checksum of its
 * code) and the values of its settings in effect. */
export type ViewPlugin = Schemas['ViewPlugin'];
/** The rights a plugin asks for: `read` in this version. */
export type PluginRole = Schemas['PluginRole'];
/** The values of a plugin's settings by key. */
export type PluginSettingValues = Schemas['PluginSettingValues'];
/** An entry of a plugin's log. */
export type PluginLogEntry = Schemas['PluginLogEntry'];
/** What went wrong with a plugin in a browser, for its log. */
export type PluginLogReport = Schemas['PluginLogReport'];
/** A layout to make: its name and, at most one of them, the id of a
 * layout to copy or a layout to start from (neither: the starter layout). */
export type NewLayout = Omit<Schemas['NewLayout'], 'layout'> & { layout?: LayoutFile };
/** What a layout's name and layout become, all at once; a `LayoutDetail`
 * read is taken as it is. */
export type LayoutChange = Omit<Schemas['LayoutChange'], 'layout'> & { layout: LayoutFile };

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
export type Restored = Schemas['BackupRestored'];
/** Automatic backups: settings, what they did, the service's backup files. */
export type AutoBackupOverview = Schemas['AutoBackupOverview'];
export type AutoBackupSettings = Schemas['AutoBackupSettings'];
export type BackupFile = Schemas['BackupFile'];
export type BackupNotice = Schemas['BackupNotice'];
export type BackupFailureKind = Schemas['BackupFailureKind'];

/** The extension packages in the data folder, with the version of the
 * extension interface this SlotPilot loads. */
export type ExtensionList = Schemas['ExtensionList'];
/** An extension package with its parts (`parts`, each with its id
 * `<package>/<part>`, kind and name, and `counts` per kind), whether an
 * editor made it (`own`), whether its plugins are approved, and `problem`
 * if it is not loaded. */
export type Extension = Schemas['Extension'];
/** A package as an upload took it: with `approval_withdrawn` if it
 * replaced one whose plugins were approved and asks for more (a new
 * plugin, more rights), so that its plugins wait for a new approval. */
export type UploadedExtension = Schemas['UploadedExtension'];
/** What a replaced package asks for beyond the approval it lost: its new
 * plugins and those asking for more rights, by their ids. */
export type ApprovalWithdrawn = Schemas['ApprovalWithdrawn'];
/** Where a part made with an editor goes: a new package (`name`), or a
 * package made with an editor (`id`); neither is a new package named as
 * the part. */
export type PackageTarget = Schemas['PackageTarget'];
export type RemovedPart = Schemas['RemovedPart'];
/** A part of a package: a theme, layout, certificate design or plugin. */
export type ExtensionPart = Schemas['ExtensionPart'];
/** How many parts of each kind a package holds. */
export type ExtensionCounts = Schemas['ExtensionCounts'];
export type ExtensionProblem = Schemas['ExtensionProblem'];

/** The id of a part as two segments of an address: `<package>/<part>`,
 * each encoded. A built-in theme's id (`standard`, `slotpilot-neon`) is
 * one segment. */
export function partPath(id: string): string {
  return id.split('/').map(encodeURIComponent).join('/');
}

/** Where administrators download the package `id` as a ZIP archive (also
 * a built-in theme, and `standard` as a template). */
export function extensionExportUrl(id: string): string {
  return `/api/extensions/${encodeURIComponent(id)}/export.zip`;
}

/** Where administrators put or delete the file `path` of the
 * certificate design `id` (`<package>/<part>`). */
function certificateFilePath(id: string, path: string): string {
  const parts = path.split('/').map(encodeURIComponent).join('/');
  return `/api/certificate-designs/${partPath(id)}/files/${parts}`;
}

/** Where administrators put or delete the image `path` of the layout
 * `id` (`<package>/<part>`). */
function layoutFilePath(id: string, path: string): string {
  const parts = path.split('/').map(encodeURIComponent).join('/');
  return `/api/layouts/${partPath(id)}/files/${parts}`;
}

/** Where anyone reads the file `path` (e.g. `images/logo.svg`) of the
 * package `id`; `version` makes the address change with the file. */
export function extensionFileUrl(id: string, path: string, version?: string): string {
  const parts = path.split('/').map(encodeURIComponent).join('/');
  const url = `/api/extensions/${encodeURIComponent(id)}/files/${parts}`;
  return version === undefined ? url : `${url}?v=${encodeURIComponent(version)}`;
}

/** The look of every page: the theme of the display and of the interface
 * as the UI applies it (`null`: the standard, also when the theme chosen
 * is gone or has a problem), the choice as stored (`chosen`) and the
 * revision of the look, which `status.appearance.revision` carries too. */
export type Appearance = Schemas['Appearance'];
/** The theme chosen per area as stored; `null`: the standard. */
export type ChosenThemes = Schemas['ChosenThemes'];
/** A theme as the UI applies it: colours per colour scheme, fonts and
 * images with the addresses of their files (`?v=` changes with each
 * file). The standard sets nothing. */
export type Theme = Schemas['Theme'];
export type ThemeFont = Schemas['ThemeFont'];
/** A theme in the list: the standard, built-in ones and uploaded ones,
 * these with their `problem` if they cannot be used. */
export type ThemeSummary = Schemas['ThemeSummary'];
/** A theme to make: its name, maybe the id of a theme to copy. */
export type NewTheme = Schemas['NewTheme'];
/** What a theme's name and values become (everything but its files);
 * a `Theme` read is taken as it is. */
export type ThemeChange = Schemas['ThemeChange'];
export type ThemeFontChange = Schemas['ThemeFontChange'];
export type ThemeFontStyle = Schemas['ThemeFontStyle'];

/** A theme's font slots. */
export type ThemeFontSlot = 'text' | 'numbers' | 'headings';

/** A place for a file in a theme: a logo or background per colour
 * scheme, or the `n`th file (from 0) of a font. */
export type ThemeSlot =
  | 'logo-light'
  | 'logo-dark'
  | 'background-light'
  | 'background-dark'
  | `font-${ThemeFontSlot}-${number}`;

/** What comes with a font file: the font's family (needed while the font
 * has none), the file's weight (`400`, `100 900`) and style. */
export interface ThemeFontUpload {
  family?: string;
  weight?: string;
  style?: ThemeFontStyle;
}

/** How the service runs, for the service page. */
export type ServiceStatus = Schemas['ServiceStatus'];

/** A line of the service's log. */
export type ServiceLogLine = Schemas['ServiceLogLine'];

/** Where administrators download the service's last log lines. */
export const SERVICE_LOG_URL = '/api/service/log.txt';

/** Where drivers or cars are exported: JSON (drivers with photos), or
 * CSV. */
export function rosterExportUrl(kind: RosterKind, format: 'json' | 'csv'): string {
  return `/api/${kind}/export.${format}`;
}

/** How a roster import went. */
export type ImportCounts = Schemas['ImportCounts'];

/** `path` about the found device `device` (its `link`), or about the
 * track profile's device for `null`; with the query parameters `more`. */
export function withDevice(
  path: string,
  device: string | null,
  more: Record<string, string> = {},
): string {
  const query = new URLSearchParams({ ...(device ? { device } : {}), ...more }).toString();
  return query ? `${path}?${query}` : path;
}

/** A refused request; `network` if the service could not be reached. */
/** What a refusal says beyond its code, where it has it: the reason for
 * programs (e.g. `forbidden_file` of `extension_invalid`), the file it is
 * in and the field whose value is not taken. */
export interface ProblemDetails {
  reason?: string;
  file?: string;
  field?: string;
}

export class ApiError extends Error {
  readonly code: ApiErrorCode | 'network';
  /** With `too_many_attempts`: seconds until the next try. */
  readonly retryAfterS: number | undefined;
  readonly details: ProblemDetails;
  /** The service's English sentence on the case (the problem's `detail`),
   * for logs; the UI shows its own text per code. */
  readonly detail: string | undefined;

  constructor(
    code: ApiErrorCode | 'network',
    retryAfterS?: number,
    details: ProblemDetails = {},
    detail?: string,
  ) {
    super(code);
    this.code = code;
    this.retryAfterS = retryAfterS;
    this.details = details;
    this.detail = detail;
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

  tokens(): Promise<ApiToken[]> {
    return this.#request('GET', '/api/tokens');
  }

  /** Makes an API token; `expiresInDays` `null`: it never expires. */
  createToken(name: string, role: Role, expiresInDays: number | null): Promise<NewApiToken> {
    return this.#request('POST', '/api/tokens', {
      name,
      role,
      expires_in_days: expiresInDays,
    } satisfies Schemas['NewTokenInput']);
  }

  revokeToken(id: number): Promise<void> {
    return this.#request('DELETE', `/api/tokens/${id}`);
  }

  /** Race control's commands, newest first: the latest, or those before
   * entry `before`. Race control and administrators. */
  commandLog(before?: number): Promise<CommandLogPage> {
    const query = before === undefined ? '' : `?before=${before}`;
    return this.#request('GET', `/api/command-log${query}`);
  }

  /** How many days the log of commands is kept; `null`: for good.
   * Administrators only. */
  async commandLogKeepDays(): Promise<number | null> {
    const settings: Schemas['CommandLogSettings'] = await this.#request(
      'GET',
      '/api/settings/command-log',
    );
    return settings.keep_days;
  }

  /** Changes how long the log is kept and removes older entries at once;
   * answers it as saved. */
  async setCommandLogKeepDays(days: number | null): Promise<number | null> {
    const settings: Schemas['CommandLogSettings'] = await this.#request(
      'PUT',
      '/api/settings/command-log',
      { keep_days: days } satisfies Schemas['CommandLogSettings'],
    );
    return settings.keep_days;
  }

  /** The web addresses whose pages may call every endpoint with an API
   * token. Administrators logged in only. */
  async corsOrigins(): Promise<string[]> {
    const settings: Schemas['CorsSettings'] = await this.#request('GET', '/api/settings/cors');
    return settings.origins;
  }

  /** Replaces the allowed web addresses; answers them as saved. */
  async setCorsOrigins(origins: string[]): Promise<string[]> {
    const settings: Schemas['CorsSettings'] = await this.#request('PUT', '/api/settings/cors', {
      origins,
    } satisfies Schemas['CorsSettings']);
    return settings.origins;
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

  /** Replaces the driver's photo with `photo` (JPEG, PNG, WebP or SVG). */
  uploadPhoto(id: number, photo: Blob): Promise<Driver> {
    return this.#send('PUT', `/api/drivers/${id}/photo`, {
      headers: { 'Content-Type': photo.type || 'application/octet-stream' },
      body: photo,
    });
  }

  deletePhoto(id: number): Promise<void> {
    return this.#request('DELETE', `/api/drivers/${id}/photo`);
  }

  /** Sends a driver's winner melody as it is. */
  uploadMelody(id: number, melody: Blob): Promise<Driver> {
    return this.#send('PUT', `/api/drivers/${id}/melody`, {
      headers: { 'Content-Type': melody.type || 'application/octet-stream' },
      body: melody,
    });
  }

  deleteMelody(id: number): Promise<void> {
    return this.#request('DELETE', `/api/drivers/${id}/melody`);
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

  /** Sends a team's winner melody as it is. */
  uploadTeamMelody(id: number, melody: Blob): Promise<Team> {
    return this.#send('PUT', `/api/teams/${id}/melody`, {
      headers: { 'Content-Type': melody.type || 'application/octet-stream' },
      body: melody,
    });
  }

  deleteTeamMelody(id: number): Promise<void> {
    return this.#request('DELETE', `/api/teams/${id}/melody`);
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

  /** Replaces the car's image with `image` (JPEG, PNG, WebP or SVG). */
  uploadCarPhoto(id: number, image: Blob): Promise<Car> {
    return this.#send('PUT', `/api/cars/${id}/photo`, {
      headers: { 'Content-Type': image.type || 'application/octet-stream' },
      body: image,
    });
  }

  deleteCarPhoto(id: number): Promise<void> {
    return this.#request('DELETE', `/api/cars/${id}/photo`);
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

  /** The extension packages in the data folder (administrators). */
  extensions(): Promise<ExtensionList> {
    return this.#request('GET', '/api/extensions');
  }

  /** Uploads the package in the ZIP archive `file` (administrators); a
   * package with the same id is refused with `extension_exists` unless
   * `replace`. A package replaced keeps its plugins' approval unless it
   * asks for more (`approval_withdrawn`). */
  uploadExtension(file: Blob, replace = false): Promise<UploadedExtension> {
    const query = replace ? '?replace=true' : '';
    return this.#send('POST', `/api/extensions${query}`, {
      headers: { 'Content-Type': 'application/zip' },
      body: file,
    });
  }

  /** Deletes the package `id` with all its parts (administrators); a
   * built-in theme is refused with `builtin_theme`. */
  deleteExtension(id: string): Promise<void> {
    return this.#request('DELETE', `/api/extensions/${encodeURIComponent(id)}`);
  }

  /** Removes the part `id` (`<package>/<part>`) of a package made with an
   * editor (administrators), with the files only it names; the last part
   * of a package is refused with `extension_last_part` unless
   * `deletePackage` lets the whole package go. */
  removeExtensionPart(id: string, deletePackage = false): Promise<RemovedPart> {
    const [pkg = '', part = ''] = id.split('/');
    const query = deletePackage ? '?delete_package=true' : '';
    return this.#request(
      'DELETE',
      `/api/extensions/${encodeURIComponent(pkg)}/parts/${encodeURIComponent(part)}${query}`,
    );
  }

  /** Switches the part `id` (`<package>/<part>`) off or on
   * (administrators); only a layout or a plugin can be switched
   * (`extension_not_switchable` otherwise). A plugin runs only while its
   * package's plugins are approved too (`setExtensionApproval`). */
  setExtensionEnabled(id: string, enabled: boolean): Promise<ExtensionEnabled> {
    const body: ExtensionEnabled = { enabled };
    const [pkg = '', part = ''] = id.split('/');
    return this.#request(
      'PUT',
      `/api/extensions/${encodeURIComponent(pkg)}/parts/${encodeURIComponent(part)}/enabled`,
      body,
    );
  }

  /** Approves the plugins of the package `id` or takes that back
   * (administrators; `extension_not_switchable` for a package without
   * plugins). Approving lets the code of all its plugins run on the
   * displays: ask first. */
  setExtensionApproval(id: string, approved: boolean): Promise<ExtensionApproval> {
    const body: ExtensionApproval = { approved };
    return this.#request('PUT', `/api/extensions/${encodeURIComponent(id)}/approval`, body);
  }

  /** The look of every page (anyone). */
  appearance(): Promise<Appearance> {
    return this.#request('GET', '/api/appearance');
  }

  /** The themes to choose from (anyone). */
  themes(): Promise<ThemeSummary[]> {
    return this.#request('GET', '/api/themes');
  }

  /** The theme `id` as the UI applies it (anyone); `unknown_theme` if
   * there is none, `theme_unusable` if it has a problem. */
  theme(id: string): Promise<Theme> {
    return this.#request('GET', `/api/themes/${partPath(id)}`);
  }

  /** Makes a theme named `name` (administrators), empty or as a copy of
   * the theme `copyOf` with its values and files (`standard` gives an
   * empty one), in the package `target` says (a new one named as the theme
   * without it); its id comes from the name. */
  createTheme(name: string, copyOf?: string | null, target?: PackageTarget): Promise<Theme> {
    const body: NewTheme = {
      name,
      ...(copyOf ? { copy_of: copyOf } : {}),
      ...(target ? { package: target } : {}),
    };
    return this.#request('POST', '/api/themes', body);
  }

  /** Changes the name, colours, fonts and background fit of the theme `id`
   * (administrators); `theme_invalid` with `details.field` for a value
   * against the rules, `builtin_theme` for a built-in one. */
  updateTheme(id: string, change: ThemeChange): Promise<Theme> {
    return this.#request('PUT', `/api/themes/${partPath(id)}`, change satisfies ThemeChange);
  }

  /** Puts `file` into the place `slot` of the theme `id` (administrators):
   * an image for a logo or background, a font for a font's file, with
   * what comes with it in `font`. */
  putThemeFile(
    id: string,
    slot: ThemeSlot,
    file: Blob,
    font: ThemeFontUpload = {},
  ): Promise<Theme> {
    const query = new URLSearchParams();
    for (const key of ['family', 'weight', 'style'] as const) {
      const value = font[key];
      if (value !== undefined) query.set(key, value);
    }
    const search = query.toString() === '' ? '' : `?${query.toString()}`;
    return this.#send(
      'PUT',
      `/api/themes/${partPath(id)}/files/${encodeURIComponent(slot)}${search}`,
      {
        headers: { 'Content-Type': file.type || 'application/octet-stream' },
        body: file,
      },
    );
  }

  /** Takes the file out of the place `slot` of the theme `id`
   * (administrators). */
  deleteThemeFile(id: string, slot: ThemeSlot): Promise<Theme> {
    return this.#request('DELETE', `/api/themes/${partPath(id)}/files/${encodeURIComponent(slot)}`);
  }

  /** Chooses the theme of each area (administrators); `null` or
   * `standard` for the standard. */
  setAppearance(chosen: ChosenThemes): Promise<Appearance> {
    return this.#request('PUT', '/api/settings/appearance', chosen satisfies ChosenThemes);
  }

  /** Automatic backups with the service's backup files (administrators). */
  autoBackups(): Promise<AutoBackupOverview> {
    return this.#request('GET', '/api/backup/auto');
  }

  /** Changes the settings of automatic backups (administrators). */
  setAutoBackups(settings: AutoBackupSettings): Promise<AutoBackupOverview> {
    return this.#request('PUT', '/api/backup/auto', settings satisfies AutoBackupSettings);
  }

  /** Makes an automatic backup at once; whether it worked is in the answer. */
  runAutoBackup(): Promise<AutoBackupOverview> {
    return this.#request('POST', '/api/backup/auto/run');
  }

  /** Replaces everything with the service's backup file `name`
   * (administrators, in setup only). The login may end with it. */
  restoreBackupFile(name: string): Promise<Restored> {
    return this.#request('POST', `/api/backup/files/${encodeURIComponent(name)}/restore`);
  }

  /** How the service runs (administrators). */
  serviceStatus(): Promise<ServiceStatus> {
    return this.#request('GET', '/api/service');
  }

  /** The service's last log lines, the oldest first (administrators). */
  async serviceLog(): Promise<ServiceLogLine[]> {
    const log: Schemas['ServiceLog'] = await this.#request('GET', '/api/service/log');
    return log.lines;
  }

  /** Asks the service to restart; it answers before it goes. */
  restartService(): Promise<void> {
    return this.#request('POST', '/api/service/restart');
  }

  /** Asks the service to stop; it answers before it goes. */
  stopService(): Promise<void> {
    return this.#request('POST', '/api/service/stop');
  }

  /** Every usable track profile, sorted by name. */
  tracks(): Promise<Profile<TrackFile>[]> {
    return this.#request('GET', '/api/tracks');
  }

  track(id: string): Promise<Profile<TrackFile>> {
    return this.#request('GET', `/api/tracks/${encodeURIComponent(id)}`);
  }

  /** Creates a track profile (administrators only); its id comes from the
   * name. With `logoFrom`, it gets the logo of that profile (a copy's). */
  createTrack(track: TrackFile, logoFrom: string | null = null): Promise<Profile<TrackFile>> {
    const query = logoFrom === null ? '' : `?logo_from=${encodeURIComponent(logoFrom)}`;
    return this.#request('POST', `/api/tracks${query}`, track);
  }

  /** Replaces the track profile's logo with `logo` (JPEG, PNG, WebP or SVG). */
  uploadTrackLogo(id: string, logo: Blob): Promise<Profile<TrackFile>> {
    return this.#send('PUT', `/api/tracks/${encodeURIComponent(id)}/logo`, {
      headers: { 'Content-Type': logo.type || 'application/octet-stream' },
      body: logo,
    });
  }

  deleteTrackLogo(id: string): Promise<void> {
    return this.#request('DELETE', `/api/tracks/${encodeURIComponent(id)}/logo`);
  }

  /** The track profile's file to download, with its logo embedded. */
  exportTrack(id: string): Promise<TrackFile> {
    return this.#request('GET', `/api/tracks/${encodeURIComponent(id)}/export.json`);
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

  /** Every preset, sorted by name; needs no login. */
  presets(): Promise<Preset[]> {
    return this.#request('GET', '/api/presets');
  }

  /** The address displays reach the service at; needs no login. */
  displayAddress(): Promise<DisplayAddress> {
    return this.#request('GET', '/api/display-address');
  }

  /** One preset; needs no login, for displays. */
  preset(slug: string): Promise<Preset> {
    return this.#request('GET', `/api/presets/${encodeURIComponent(slug)}`);
  }

  /** Saves a new preset; its slug comes from the name. */
  createPreset(name: string, settings: Record<string, unknown>): Promise<Preset> {
    return this.#request('POST', '/api/presets', {
      name,
      settings,
    } satisfies Schemas['PresetInput']);
  }

  /** Changes name and settings, and whether the menu lists the preset if
   * `inMenu` is given (else that stays); the slug, and so the link, stays. */
  updatePreset(
    slug: string,
    name: string,
    settings: Record<string, unknown>,
    inMenu?: boolean,
  ): Promise<Preset> {
    return this.#request('PUT', `/api/presets/${encodeURIComponent(slug)}`, {
      name,
      settings,
      ...(inMenu === undefined ? {} : { in_menu: inMenu }),
    } satisfies Schemas['PresetInput']);
  }

  deletePreset(slug: string): Promise<void> {
    return this.#request('DELETE', `/api/presets/${encodeURIComponent(slug)}`);
  }

  /** The sample race to preview race views with and its scenes; needs no
   * login. */
  previewSample(): Promise<PreviewSample> {
    return this.#request('GET', '/api/preview/sample');
  }

  /** Every saved result, newest first; needs no login. */
  results(): Promise<ResultSummary[]> {
    return this.#request('GET', '/api/results');
  }

  /** The lap records of every track profile, by its name; needs no login. */
  records(): Promise<TrackRecords[]> {
    return this.#request('GET', '/api/records');
  }

  /** The laps to drive against on the track profile `track`; needs no
   * login. */
  ghostLaps(track: string): Promise<GhostLaps> {
    return this.#request('GET', `/api/records/ghosts?track=${encodeURIComponent(track)}`);
  }

  /** What the slide show shows, with the records of the track `track`
   * (the chosen one's id), if given. */
  slideshow(track?: string | null): Promise<Slideshow> {
    const query = track ? `?track=${encodeURIComponent(track)}` : '';
    return this.#request('GET', `/api/slideshow${query}`);
  }

  /** Changes which slides the slide show shows and its times (race
   * control). */
  setSlideshowSettings(settings: SlideshowSettings): Promise<SlideshowSettings> {
    return this.#request(
      'PUT',
      '/api/slideshow/settings',
      settings satisfies Schemas['SlideshowSettings'],
    );
  }

  /** Adds an image to the slide show, after the others (race control). */
  addSlideshowImage(image: Blob): Promise<SlideImage> {
    return this.#send('POST', '/api/slideshow/images', {
      headers: { 'Content-Type': image.type || 'application/octet-stream' },
      body: image,
    });
  }

  deleteSlideshowImage(id: number): Promise<void> {
    return this.#request('DELETE', `/api/slideshow/images/${id}`);
  }

  /** The key figures of every driver, car and saved team in `range`;
   * needs no login. */
  statistics(range: StatisticsRange): Promise<StatisticsOverview> {
    return this.#request('GET', `/api/statistics${rangeQuery(range)}`);
  }

  /** A driver's statistics in `range`; needs no login. */
  driverStatistics(id: number, range: StatisticsRange): Promise<DriverStatistics> {
    return this.#request('GET', `/api/statistics/drivers/${id}${rangeQuery(range)}`);
  }

  /** A car's statistics in `range`; needs no login. */
  carStatistics(id: number, range: StatisticsRange): Promise<CarStatistics> {
    return this.#request('GET', `/api/statistics/cars/${id}${rangeQuery(range)}`);
  }

  /** A saved team's statistics in `range`; needs no login. */
  teamStatistics(id: number, range: StatisticsRange): Promise<TeamStatistics> {
    return this.#request('GET', `/api/statistics/teams/${id}${rangeQuery(range)}`);
  }

  /** The duel record of two drivers in `range`; needs no login. */
  duel(first: number, second: number, range: StatisticsRange): Promise<Duel> {
    const ids = { first: String(first), second: String(second) };
    return this.#request('GET', `/api/statistics/duel${rangeQuery(range, ids)}`);
  }

  /** Every race evening, the open one first; needs no login. */
  evenings(): Promise<Evening[]> {
    return this.#request('GET', '/api/evenings');
  }

  /** An evening with its overview; needs no login. */
  evening(id: number): Promise<EveningDetail> {
    return this.#request('GET', `/api/evenings/${id}`);
  }

  /** Begins an evening from a template (only in setup). */
  startEvening(template: number, name: string | null): Promise<Evening> {
    return this.#request('POST', '/api/evenings', {
      template,
      name,
    } satisfies Schemas['EveningStart']);
  }

  skipEveningSection(id: number, section: number): Promise<Evening> {
    return this.#request('POST', `/api/evenings/${id}/skip`, {
      section,
    } satisfies Schemas['EveningSectionChoice']);
  }

  repeatEveningSection(id: number, section: number): Promise<Evening> {
    return this.#request('POST', `/api/evenings/${id}/repeat`, {
      section,
    } satisfies Schemas['EveningSectionChoice']);
  }

  finishEvening(id: number): Promise<Evening> {
    return this.#request('POST', `/api/evenings/${id}/finish`);
  }

  deleteEvening(id: number): Promise<void> {
    return this.#request('DELETE', `/api/evenings/${id}`);
  }

  /** The evening templates, by name; needs no login. */
  eveningTemplates(): Promise<EveningTemplate[]> {
    return this.#request('GET', '/api/evenings/templates');
  }

  createEveningTemplate(input: EveningTemplateInput): Promise<EveningTemplate> {
    return this.#request('POST', '/api/evenings/templates', input);
  }

  updateEveningTemplate(id: number, input: EveningTemplateInput): Promise<EveningTemplate> {
    return this.#request('PUT', `/api/evenings/templates/${id}`, input);
  }

  deleteEveningTemplate(id: number): Promise<void> {
    return this.#request('DELETE', `/api/evenings/templates/${id}`);
  }

  /** Every series with its rounds, open ones first; needs no login. */
  seriesList(): Promise<Series[]> {
    return this.#request('GET', '/api/series');
  }

  /** A series with its table; needs no login. */
  series(id: number): Promise<SeriesDetail> {
    return this.#request('GET', `/api/series/${id}`);
  }

  createSeries(input: SeriesInput): Promise<Series> {
    return this.#request('POST', '/api/series', input);
  }

  updateSeries(id: number, input: SeriesInput): Promise<Series> {
    return this.#request('PUT', `/api/series/${id}`, input);
  }

  deleteSeries(id: number): Promise<void> {
    return this.#request('DELETE', `/api/series/${id}`);
  }

  /** Closes a series (read only) or opens it again. */
  closeSeries(id: number, closed: boolean): Promise<Series> {
    return this.#request('PUT', `/api/series/${id}/closed`, {
      closed,
    } satisfies Schemas['SeriesClosedBody']);
  }

  addSeriesRound(id: number, round: SeriesRoundInput): Promise<Series> {
    return this.#request('POST', `/api/series/${id}/rounds`, round);
  }

  updateSeriesRound(id: number, round: number, input: SeriesRoundInput): Promise<Series> {
    return this.#request('PUT', `/api/series/${id}/rounds/${round}`, input);
  }

  deleteSeriesRound(id: number, round: number): Promise<Series> {
    return this.#request('DELETE', `/api/series/${id}/rounds/${round}`);
  }

  /** Assigns saved result `result` to a round (`null`: the first without a
   * race, else a new one). */
  assignToSeries(id: number, result: number, round: number | null): Promise<Series> {
    return this.#request('POST', `/api/series/${id}/assign`, {
      result,
      round,
    } satisfies Schemas['SeriesAssignBody']);
  }

  unassignFromSeries(id: number, result: number): Promise<Series> {
    return this.#request('POST', `/api/series/${id}/unassign`, {
      result,
    } satisfies Schemas['SeriesUnassignBody']);
  }

  /** The points schemes built in and saved; needs no login. */
  pointsSchemes(): Promise<PointsSchemes> {
    return this.#request('GET', '/api/series/schemes');
  }

  createPointsScheme(name: string, scheme: PointsScheme): Promise<SchemeTemplate> {
    return this.#request('POST', '/api/series/schemes', {
      name,
      scheme,
    } satisfies Schemas['PointsSchemeBody']);
  }

  deletePointsScheme(id: number): Promise<void> {
    return this.#request('DELETE', `/api/series/schemes/${id}`);
  }

  /** The series and round results saved from now on go to (`null`: none). */
  chooseSeries(choice: SeriesChoice | null): Promise<void> {
    return this.#request('PUT', '/api/series/choice', {
      choice,
    } satisfies Schemas['SeriesChoiceBody']);
  }

  /** What a result file of another installation holds, and who its
   * drivers are here. */
  previewSeriesImport(id: number, file: unknown): Promise<ImportPreview> {
    return this.#request('POST', `/api/series/${id}/import/preview`, file);
  }

  importIntoSeries(
    id: number,
    file: unknown,
    drivers: ImportDriverChoice[],
    round: number | null,
  ): Promise<SeriesImported> {
    return this.#request('POST', `/api/series/${id}/import`, {
      file: file as RaceResult,
      drivers,
      round,
    } satisfies Schemas['SeriesImportBody']);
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

  /** Names run `run` (all its results), or takes the name away with an
   * empty name or `null`; race control and administrators. */
  setRunName(run: string, name: string | null): Promise<RunName> {
    return this.#request('PUT', `/api/runs/${encodeURIComponent(run)}/name`, { name });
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

  /** Keeps the texts of saved result `id`'s certificates with it, so a
   * reprint looks the same. Race control and administrators only. */
  setCertificate(id: number, texts: CertificateTexts): Promise<SavedResult> {
    return this.#request('PUT', `/api/results/${id}/certificate`, texts);
  }

  /** Forgets the texts of saved result `id`'s certificates: they are filled
   * in from the result again. */
  forgetCertificate(id: number): Promise<SavedResult> {
    return this.#request('DELETE', `/api/results/${id}/certificate`);
  }

  /** The design of certificates printed last; needs no login. */
  certificateSettings(): Promise<CertificateSettings> {
    return this.#request('GET', '/api/settings/certificates');
  }

  /** Remembers the design chosen (race control and administrators): a
   * design built in by its name, or one of one's own by its id
   * (`unknown_certificate_design` if there is none,
   * `certificate_design_unusable` if it has a problem). */
  setCertificateSettings(settings: CertificateSettings): Promise<CertificateSettings> {
    return this.#request('PUT', '/api/settings/certificates', settings);
  }

  /** The certificate designs of one's own (anyone), sorted by id, those
   * with a problem too; the designs built into the UI are not listed. */
  certificateDesigns(): Promise<CertificateDesignSummary[]> {
    return this.#request('GET', '/api/certificate-designs');
  }

  /** The certificate design of one's own `id` as the UI draws it (anyone);
   * `unknown_certificate_design` if there is none,
   * `certificate_design_unusable` if it has a problem. */
  certificateDesign(id: string): Promise<CertificateDesignDetail> {
    return this.#request('GET', `/api/certificate-designs/${partPath(id)}`);
  }

  /** Makes a certificate design named `name` (administrators): the
   * starter layout, or a copy of the design of one's own `copyOf` with its
   * design and files (`unknown_certificate_design` if there is none,
   * `certificate_design_unusable` if it has a problem), in the package
   * `target` says (a new one named as the design without it); its id comes
   * from the name. */
  createCertificateDesign(
    name: string,
    copyOf?: string | null,
    target?: PackageTarget,
  ): Promise<CertificateDesignDetail> {
    const body: NewCertificateDesign = {
      name,
      ...(copyOf ? { copy_of: copyOf } : {}),
      ...(target ? { package: target } : {}),
    };
    return this.#request('POST', '/api/certificate-designs', body);
  }

  /** Replaces the name and the whole design of the certificate design `id`
   * (administrators); the files it no longer names are removed.
   * `certificate_design_invalid` with `details.field` (`name`,
   * `design.fields[3].x`) for a value against the rules. */
  updateCertificateDesign(
    id: string,
    change: CertificateDesignChange,
  ): Promise<CertificateDesignDetail> {
    return this.#request(
      'PUT',
      `/api/certificate-designs/${partPath(id)}`,
      change satisfies CertificateDesignChange,
    );
  }

  /** Puts `file` into the certificate design `id` at `path`
   * (administrators), e.g. `images/frame.svg` or `fonts/club-0.woff2`: an
   * image or a font whose content fits the extension. The design names it
   * with `updateCertificateDesign` after; until then the answer's `files`
   * do not list it. */
  putCertificateFile(id: string, path: string, file: Blob): Promise<CertificateDesignDetail> {
    return this.#send('PUT', certificateFilePath(id, path), {
      headers: { 'Content-Type': file.type || 'application/octet-stream' },
      body: file,
    });
  }

  /** Takes the file at `path` out of the certificate design `id`
   * (administrators); one the design still names is refused with
   * `certificate_design_invalid`, `reason` `missing_file`. */
  deleteCertificateFile(id: string, path: string): Promise<CertificateDesignDetail> {
    return this.#request('DELETE', certificateFilePath(id, path));
  }

  /** The layouts (anyone), sorted by id, those that are off or have a
   * problem too. */
  layouts(): Promise<LayoutSummary[]> {
    return this.#request('GET', '/api/layouts');
  }

  /** The layout `id` as the UI draws it (anyone), also one that is off;
   * `unknown_layout` if there is none, `layout_unusable` if it has a
   * problem. */
  layout(id: string): Promise<LayoutDetail> {
    return this.#request('GET', `/api/layouts/${partPath(id)}`);
  }

  /** What displays need for the race views of packages (anyone): the
   * layouts and plugins that are on and usable, with the revision of the
   * views. */
  viewPackages(): Promise<ViewPackages> {
    return this.#request('GET', '/api/views');
  }

  /** The plugins (administrators), sorted by id, those that are off or
   * have a problem too. */
  plugins(): Promise<Plugin[]> {
    return this.#request('GET', '/api/plugins');
  }

  /** The plugin `id` (administrators); `unknown_plugin` if there is
   * none. */
  plugin(id: string): Promise<Plugin> {
    return this.#request('GET', `/api/plugins/${partPath(id)}`);
  }

  /** Replaces the values of the settings of the plugin `id`
   * (administrators), all at once; one left out has its default.
   * `plugin_settings_invalid` with `details.field` the key and
   * `details.reason` a code of `form.problem.<code>` (or `wrong_type`,
   * `unknown_key`) for a value not taken, `plugin_unusable` for a plugin
   * with a problem. */
  setPluginSettings(id: string, values: PluginSettingValues): Promise<Plugin> {
    return this.#request('PUT', `/api/plugins/${partPath(id)}/settings`, values);
  }

  /** The log of the plugin `id` (administrators), oldest first: only the
   * entries after the number `after` if given. */
  pluginLog(id: string, after?: number): Promise<PluginLogEntry[]> {
    const query = after === undefined ? '' : `?after=${after}`;
    return this.#request<{ entries: PluginLogEntry[] }>(
      'GET',
      `/api/plugins/${partPath(id)}/log${query}`,
    ).then((log) => log.entries);
  }

  /** Writes what went wrong with the plugin `id` in this browser into its
   * log; only with an administrator's login. */
  reportPluginError(id: string, report: PluginLogReport): Promise<void> {
    return this.#request('POST', `/api/plugins/${partPath(id)}/log`, report);
  }

  /** Makes a layout (administrators), on at once: the starter layout, a
   * copy of the layout `copy_of` with its images (`unknown_layout`,
   * `layout_unusable`) or the `layout` given (`layout_invalid` with
   * `details.field`), in the package `package` says (a new one named as
   * the layout without it); its id comes from the name. */
  createLayout(layout: NewLayout): Promise<LayoutDetail> {
    return this.#request('POST', '/api/layouts', layout);
  }

  /** Replaces the name and the whole layout of the layout `id`
   * (administrators); the images it no longer names are removed.
   * `layout_invalid` with `details.field` (`name`,
   * `layout.variants.wide.blocks[3].x`) for a value against the rules. */
  updateLayout(id: string, change: LayoutChange): Promise<LayoutDetail> {
    return this.#request('PUT', `/api/layouts/${partPath(id)}`, change);
  }

  /** Puts the image `file` into the layout `id` at `path`
   * (administrators), e.g. `images/sponsor.png`, its content fitting the
   * extension. The layout names it with `updateLayout` after; until then
   * the answer's `files` do not list it. */
  putLayoutFile(id: string, path: string, file: Blob): Promise<LayoutDetail> {
    return this.#send('PUT', layoutFilePath(id, path), {
      headers: { 'Content-Type': file.type || 'application/octet-stream' },
      body: file,
    });
  }

  /** Takes the image at `path` out of the layout `id` (administrators);
   * one the layout still names is refused with `layout_invalid`, `reason`
   * `missing_file`. */
  deleteLayoutFile(id: string, path: string): Promise<LayoutDetail> {
    return this.#request('DELETE', layoutFilePath(id, path));
  }

  /** The service's version and source; needs no login. */
  about(): Promise<Schemas['About']> {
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
    const reply: Schemas['Voices'] = await this.#request('GET', '/api/speech/voices');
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
    throw new ApiError(problemCode(await response.json().catch(() => null)));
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
    return this.#request('PUT', '/api/speech/prepare', {
      items,
    } satisfies Schemas['SpeechToPrepare']);
  }

  /** The voices of the Piper catalogue on the internet (administrators). */
  async voiceCatalog(): Promise<CatalogVoice[]> {
    const reply: Schemas['VoiceCatalog'] = await this.#request(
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

  /** The sign-up desk and the sign-ups (race control). */
  signups(): Promise<SignupOverview> {
    return this.#request('GET', '/api/signups');
  }

  /** Opens the sign-up for `hours` with a new key. */
  openSignup(hours: number): Promise<SignupDesk> {
    return this.#request('POST', '/api/signups/open', {
      hours,
    } satisfies Schemas['SignupOpening']);
  }

  closeSignup(): Promise<SignupDesk> {
    return this.#request('POST', '/api/signups/close');
  }

  /** Sets the Wi-Fi shown beside the sign-up's link, or none (administrators). */
  setSignupWifi(wifi: Wifi | null): Promise<SignupDesk> {
    return this.#request('PUT', '/api/signups/wifi', { wifi } satisfies Schemas['SignupWifi']);
  }

  /** Accepts, merges or rejects a sign-up. */
  decideSignup(id: number, decision: SignupDecision): Promise<Signup> {
    return this.#request('POST', `/api/signups/${id}/decide`, decision);
  }

  /** What the guests' sign-up form offers, with the key of the link. */
  signupForm(key: string): Promise<SignupForm> {
    return this.#request('GET', `/api/signup?key=${encodeURIComponent(key)}`);
  }

  /** Signs a guest up, with their photo and their new car's, if any. */
  signUp(
    key: string,
    input: SignupInput,
    photo: Blob | null,
    carPhoto: Blob | null,
  ): Promise<SignedUp> {
    const form = new FormData();
    form.append('data', new Blob([JSON.stringify(input)], { type: 'application/json' }));
    if (photo) form.append('photo', photo, 'photo');
    if (carPhoto) form.append('car_photo', carPhoto, 'car');
    return this.#send('POST', `/api/signup?key=${encodeURIComponent(key)}`, { body: form });
  }

  /** What the sign-up's QR codes carry while it is open; needs no login,
   * for displays. `null` while it is closed. */
  async signupCodes(): Promise<SignupCodes | null> {
    try {
      return await this.#request('GET', '/api/signup/codes');
    } catch (error) {
      if (error instanceof ApiError && error.code === 'signup_closed') return null;
      throw error;
    }
  }

  /** What became of a guest's sign-up, by its token. */
  signupStatus(token: string): Promise<GuestSignup> {
    return this.#request('GET', `/api/signup/status?token=${encodeURIComponent(token)}`);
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

  /** How saved results are worked out (administrators only). */
  resultSettings(): Promise<ResultSettings> {
    return this.#request('GET', '/api/settings/results');
  }

  /** Changes how saved results are worked out (administrators only). */
  setResultSettings(settings: ResultSettings): Promise<ResultSettings> {
    return this.#request(
      'PUT',
      '/api/settings/results',
      settings satisfies Schemas['ResultSettings'],
    );
  }

  /** Where the logo for printouts and that of the chosen track profile
   * are served (anyone). */
  printSettings(): Promise<PrintSettings> {
    return this.#request('GET', '/api/settings/print');
  }

  /** Replaces the logo for printouts with the image `file`, sent as it is
   * (administrators only). */
  putPrintLogo(file: Blob): Promise<PrintSettings> {
    return this.#send('PUT', '/api/print-logo', {
      headers: { 'Content-Type': file.type || 'application/octet-stream' },
      body: file,
    });
  }

  /** Deletes the logo for printouts; none is no error (administrators
   * only). */
  deletePrintLogo(): Promise<PrintSettings> {
    return this.#request('DELETE', '/api/print-logo');
  }

  /** What opens in a browser after the service starts (administrators
   * only). */
  browserSettings(): Promise<BrowserSettings> {
    return this.#request('GET', '/api/settings/browser');
  }

  setBrowserSettings(settings: BrowserSettings): Promise<BrowserSettings> {
    return this.#request('PUT', '/api/settings/browser', settings);
  }

  /** The address for displays, fixed or worked out (administrators
   * only). */
  displayAddressSettings(): Promise<DisplayAddressSettings> {
    return this.#request('GET', '/api/settings/display-address');
  }

  setDisplayAddressSettings(input: DisplayAddressInput): Promise<DisplayAddressSettings> {
    return this.#request('PUT', '/api/settings/display-address', input);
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
    return this.#request('PUT', '/api/diagnostics/latency', {
      on,
    } satisfies Schemas['LatencySwitch']);
  }

  /** Forgets how long passes took to show. Administrators only. */
  clearLatency(): Promise<void> {
    return this.#request('DELETE', '/api/diagnostics/latency');
  }

  /** Switches a lane's relay (`lane` counting from 0) to test the wiring;
   * in setup only. */
  testLanePower(lane: number, on: boolean): Promise<TrackDiagnostics> {
    return this.#request('POST', '/api/diagnostics/track/power', {
      lane,
      on,
    } satisfies Schemas['LanePower']);
  }

  /** Lights one lamp of the LED start light `device` alone to test which
   * LEDs it has, or with `null` none; in setup only. */
  testStartLight(device: string, lamp: Lamp | null): Promise<TrackDiagnostics> {
    return this.#request('POST', '/api/diagnostics/track/lights', {
      device,
      lamp,
    } satisfies Schemas['LampTest']);
  }

  /** The controller of the chosen track profile and its OSRP device, with
   * its settings read afresh (with `brief`, only what is known without
   * asking the device, e.g. for a list); or, with `device` (a found
   * device's `link`), that device through a session of its own, opened
   * now if need be. Administrators. */
  controllerPage(device: string | null = null, brief = false): Promise<ControllerPage> {
    return this.#request(
      'GET',
      withDevice('/api/controller', device, brief ? { brief: 'true' } : {}),
    );
  }

  /** The OSRP devices found without connecting to any (USB serial ports,
   * the network's announcements, the last Bluetooth LE search).
   * Administrators. */
  foundControllers(): Promise<FoundDevice[]> {
    return this.#request('GET', '/api/controller/devices');
  }

  /** Changes settings of the OSRP device together; whether some wait for
   * a restart. Administrators, in setup only. */
  async changeControllerSettings(
    changes: Record<string, string>,
    device: string | null = null,
  ): Promise<boolean> {
    const changed: Schemas['SettingsChanged'] = await this.#request(
      'PUT',
      withDevice('/api/controller/settings', device),
      { changes } satisfies Schemas['SettingChanges'],
    );
    return changed.restart;
  }

  /** What a firmware image is, held against the OSRP device. */
  checkFirmware(image: Blob, device: string | null = null): Promise<FirmwareCheck> {
    return this.#send('POST', withDevice('/api/controller/firmware/check', device), {
      headers: { 'Content-Type': 'application/octet-stream' },
      body: image,
    });
  }

  /** Begins updating the OSRP device with `image` over its serial link;
   * `firmwareUpdate` follows it until the device kept the new firmware.
   * Administrators, in setup only. */
  updateFirmware(image: Blob, version: string | null, device: string | null = null): Promise<void> {
    const query = new URLSearchParams();
    if (version) query.set('version', version);
    if (device) query.set('device', device);
    const text = query.toString();
    return this.#send('POST', `/api/controller/firmware${text ? `?${text}` : ''}`, {
      headers: { 'Content-Type': 'application/octet-stream' },
      body: image,
    });
  }

  /** How the firmware update stands. */
  firmwareUpdate(): Promise<FirmwareUpdate> {
    return this.#request('GET', '/api/controller/firmware');
  }

  /** Names the OSRP device (empty for none). Administrators, in setup
   * only. */
  nameController(name: string, device: string | null = null): Promise<void> {
    return this.#request('PUT', withDevice('/api/controller/name', device), {
      name,
    } satisfies Schemas['ControllerName']);
  }

  /** Restarts the OSRP device. Administrators, in setup only. */
  restartController(device: string | null = null): Promise<void> {
    return this.#request('POST', withDevice('/api/controller/restart', device));
  }

  /** Which devices that are part of the machine itself the service could
   * connect to: whether it runs on a Raspberry Pi with its GPIO pins. */
  serviceHost(): Promise<ServiceHost> {
    return this.#request('GET', '/api/diagnostics/host');
  }

  /** The serial ports of the service machine (USB first), each with what
   * its USB descriptors say and, on Linux, followed by its stable links in
   * `/dev/serial/by-id`; listed, never opened. */
  serialPorts(): Promise<SerialPort[]> {
    return this.#request('GET', '/api/diagnostics/ports');
  }

  /** The OSRP devices found on the network so far; the first call starts
   * looking, so ask again a moment later. */
  osrpDevices(): Promise<OsrpDevice[]> {
    return this.#request('GET', '/api/diagnostics/osrp');
  }

  /** The last search for OSRP devices over Bluetooth LE, and whether one
   * runs. */
  bleSearch(): Promise<BleSearch> {
    return this.#request('GET', '/api/diagnostics/ble');
  }

  /** Starts a search for OSRP devices over Bluetooth LE (a few seconds);
   * refused while a run is under way. */
  startBleSearch(): Promise<void> {
    return this.#request('POST', '/api/diagnostics/ble');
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
    return this.#request('PUT', '/api/diagnostics/connector/raw', {
      on,
    } satisfies Schemas['RawLogging']);
  }

  /** Sets every output of the controller under test (`null`: hands them
   * back). */
  connectorTestOutputs(outputs: boolean[] | null): Promise<void> {
    return this.#request('PUT', '/api/diagnostics/connector/outputs', {
      outputs,
    } satisfies Schemas['TestOutputs']);
  }

  /** Sets up the pins of the OSRP device under test (a pin not given is
   * off); the test connects again with them. */
  connectorTestPins(pins: Schemas['TestPinChoice'][]): Promise<void> {
    return this.#request('PUT', '/api/diagnostics/connector/pins', {
      pins,
    } satisfies Schemas['TestPins']);
  }

  /** Presses something on the simulator under test (`lane` from 0). */
  connectorTestSim(action: Schemas['SimAction'], lane: number): Promise<void> {
    return this.#request('POST', '/api/diagnostics/connector/sim', {
      action,
      lane,
    } satisfies Schemas['TestSimAction']);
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
      // Some answers have no body: every 204, and a 202 without more to say
      // than that the service goes on with it.
      const text = await response.text();
      return (text === '' ? undefined : JSON.parse(text)) as T;
    }
    const refusal = (await response.json().catch(() => null)) as {
      retry_after_s?: unknown;
      reason?: unknown;
      file?: unknown;
      field?: unknown;
      detail?: unknown;
    } | null;
    const retry = refusal?.retry_after_s;
    const details: ProblemDetails = {};
    for (const key of ['reason', 'file', 'field'] as const) {
      const value = refusal?.[key];
      if (typeof value === 'string') details[key] = value;
    }
    const detail = refusal?.detail;
    throw new ApiError(
      problemCode(refusal),
      typeof retry === 'number' ? retry : undefined,
      details,
      typeof detail === 'string' ? detail : undefined,
    );
  }
}

/** The text that explains a failed request, in the UI language. */
export function apiErrorText(
  error: unknown,
  t: (key: MessageKey, params?: Params) => string,
): string {
  const code = error instanceof ApiError ? error.code : 'internal';
  // A refused profile has rules the form does not check, such as those of
  // a file imported: the service names the one it breaks.
  const rule = error instanceof ApiError ? error.detail : undefined;
  if (code === 'invalid_profile' && rule) return t('profiles.invalid_because', { rule });
  return t(`api_error.${code}`, {
    seconds: error instanceof ApiError ? (error.retryAfterS ?? 1) : 1,
    min: MIN_PASSWORD_CHARS,
    mib: MAX_PHOTO_BYTES / 1024 / 1024,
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
