// The client of the service's JSON HTTP API: a method per request the UI
// makes. The types and helpers of each area are in the area's module.

import { licenseEntries, type LicenseEntry } from '../about';
import {
  lapQuery,
  type LanePasses,
  type LapPeriod,
  type LapProfile,
  type LapRange,
  type LapsDeleted,
  type LapsPage,
  type LapsSummary,
} from './laps';
import type { Profile, RaceFile, TrackFile } from '../profiles';
import type { RosterKind } from '../transfer';
import type { PinsQuery } from '../wiring';
import {
  type CertificateDesignChange,
  type CertificateDesignDetail,
  type CertificateDesignSummary,
  certificateFilePath,
  type NewCertificateDesign,
} from './certificateDesigns';
import {
  type BleSearch,
  type CarreraCuSearch,
  type ConnectorTestSpec,
  type ConnectorTestStatus,
  type ControllerPage,
  type FirmwareCheck,
  type FirmwareUpdate,
  type FoundDevice,
  type DevicePins,
  type KnownPins,
  type Lamp,
  type OsrpDevice,
  type SerialPort,
  type ServiceHost,
  type TrackController,
  type TrackDiagnostics,
  withDevice,
} from './controllers';
import type {
  DisplayAddress,
  Preset,
  PreviewSample,
  SlideImage,
  Slideshow,
  SlideshowSettings,
} from './displays';
import {
  type DataImport,
  type DataImportChoice,
  type DataImportDone,
  type DataImportPreview,
  type DataImportProgress,
  type DataImportReport,
  DATA_IMPORTS_URL,
  type ImportUpload,
  type SendFile,
  sendFile,
  type SourceContent,
  type SourceFormat,
} from './dataImports';
import { ApiError, problemCode, type ProblemDetails } from './errors';
import type {
  Evening,
  EveningDetail,
  EveningInput,
  EveningTemplate,
  EveningTemplateInput,
  EveningTemplateSection,
} from './evenings';
import {
  type ExtensionApproval,
  type ExtensionEnabled,
  type ExtensionList,
  type PackageTarget,
  partPath,
  type Plugin,
  type PluginLogEntry,
  type PluginLogReport,
  type PluginSettingValues,
  type RemovedPart,
  type UploadedExtension,
} from './extensions';
import {
  type LayoutChange,
  type LayoutDetail,
  layoutFilePath,
  type LayoutSummary,
  type NewLayout,
  type ViewPackages,
} from './layouts';
import type {
  CertificateSettings,
  CertificateTexts,
  GhostLaps,
  GivePenalty,
  LiveRun,
  MakeCorrection,
  RaceResult,
  ResultSummary,
  RunName,
  SavedResult,
  TrackRecords,
} from './results';
import type {
  Car,
  CarInput,
  Driver,
  DriverImportDecision,
  DriverImportEntry,
  DriverInput,
  GuestSignup,
  ImportCounts,
  LastDriven,
  SignedUp,
  Signup,
  SignupCodes,
  SignupDecision,
  SignupDesk,
  SignupForm,
  SignupInput,
  SignupOverview,
  Team,
  TeamInput,
  Wifi,
} from './roster';
import type { EntrantInput } from '../protocol';
import type { Schemas } from './schemas';
import type {
  ImportDriverChoice,
  ImportPreview,
  PointsScheme,
  PointsSchemes,
  SchemeTemplate,
  Series,
  SeriesDetail,
  SeriesImported,
  SeriesInput,
} from './series';
import {
  fileNameOf,
  type NamedFile,
  SERIES_PACKAGES_URL,
  type SeriesPackageChoices,
  type SeriesPackageImported,
  seriesPackagePath,
  type SeriesPackagePreview,
  type SeriesPackageUpload,
} from './seriesPackages';
import type {
  AutoBackupOverview,
  AutoBackupSettings,
  Restored,
  ServiceLogLine,
  ServiceStatus,
  UpdateCheck,
} from './service';
import type {
  BrowserSettings,
  DisplayAddressInput,
  DisplayAddressSettings,
  PrintSettings,
  LapLogSettings,
  ResultSettings,
  Settings,
} from './settings';
import type {
  CatalogVoice,
  EntryRequest,
  InstalledVoice,
  InstalledVoices,
  PrepareItem,
  SpeechCache,
  SpeechChoice,
  SpeechSettingsReply,
  Voice,
  VoiceDownload,
} from './speech';
import {
  type Activity,
  type CarStatistics,
  type DriverStatistics,
  type Duel,
  rangeQuery,
  type StatisticsOverview,
  type StatisticsRange,
  type TeamStatistics,
} from './statistics';
import type {
  Appearance,
  ChosenThemes,
  NewTheme,
  Theme,
  ThemeChange,
  ThemeFontUpload,
  ThemeSlot,
  ThemeSummary,
} from './themes';
import type { ApiToken, CommandLogPage, Me, NewApiToken, Role, User } from './users';

type Fetch = (url: string, init: RequestInit) => Promise<Response>;

const uploadPath = (id: string) => `${DATA_IMPORTS_URL}/uploads/${encodeURIComponent(id)}`;

export class Api {
  #fetch: Fetch;
  #sendFile: SendFile;

  constructor(fetchFn: Fetch = (url, init) => fetch(url, init), fileFn: SendFile = sendFile) {
    this.#fetch = fetchFn;
    this.#sendFile = fileFn;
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

  /** The laps of `range`, newest first: the latest, or those before
   * `before`, `older` of the page before. Race control and administrators,
   * as all of the lap log. */
  laps(range: LapRange, before?: string): Promise<LapsPage> {
    return this.#request('GET', `/api/laps${lapQuery({ ...range, before })}`);
  }

  /** The totals of the laps of `range`. */
  lapTotals(range: LapRange): Promise<LapsSummary> {
    return this.#request('GET', `/api/laps/totals${lapQuery(range)}`);
  }

  /** The tracks of the lap log. */
  lapTracks(): Promise<LapProfile[]> {
    return this.#request('GET', '/api/laps/tracks');
  }

  /** The passes that did not count, by track lane; of `range` only the
   * period, track, lane, kind and origin matter. */
  uncountedPasses(range: LapRange): Promise<LanePasses[]> {
    return this.#request('GET', `/api/laps/passes${lapQuery(range)}`);
  }

  /** What deleting `period` would take. Administrators only. */
  lapDeletion(period: LapPeriod): Promise<LapsDeleted> {
    return this.#request('GET', `/api/laps/deletion${lapQuery(period)}`);
  }

  /** Deletes the laps of `period` for good. Administrators only. */
  deleteLaps(period: LapPeriod): Promise<LapsDeleted> {
    return this.#request('DELETE', `/api/laps${lapQuery(period)}`);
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

  /** When the drivers last drove; those without a saved run are left
   * out. */
  lastDriven(): Promise<LastDriven[]> {
    return this.#request('GET', '/api/drivers/last-driven');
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

  /** Forgets which driver of other installations this one is. */
  disconnectDriver(id: number): Promise<void> {
    return this.#request('DELETE', `/api/drivers/${id}/connections`);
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

  /** Forgets which team of other installations this one is. */
  disconnectTeam(id: number): Promise<void> {
    return this.#request('DELETE', `/api/teams/${id}/connections`);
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

  /** Forgets which car of other installations this one is. */
  disconnectCar(id: number): Promise<void> {
    return this.#request('DELETE', `/api/cars/${id}/connections`);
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

  /** Who the drivers of a drivers file are here; nothing is saved. */
  previewDriversImport(file: unknown): Promise<DriverImportEntry[]> {
    return this.#request('POST', '/api/drivers/import/preview', { file });
  }

  /** Adds the drivers of a drivers file: new ones, and of the others those
   * `decisions` say. */
  importDrivers(file: unknown, decisions: DriverImportDecision[]): Promise<ImportCounts> {
    return this.#request('POST', '/api/drivers/import', { file, decisions });
  }

  /** Adds the cars of a cars file; clashing names in `replace` are
   * replaced, other clashes skipped. */
  importCars(file: unknown, replace: string[]): Promise<ImportCounts> {
    return this.#request('POST', '/api/cars/import', { file, replace });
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

  /** Has the service ask GitHub for newer versions (administrators). */
  checkForUpdate(): Promise<UpdateCheck> {
    return this.#request('POST', '/api/service/update-check');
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

  /** How much went on at the track in `range`; needs no login. */
  activity(range: StatisticsRange): Promise<Activity> {
    return this.#request('GET', `/api/statistics/activity${rangeQuery(range)}`);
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

  /** Begins a planned evening with who is there; what is missing is as
   * planned (only in setup, while no other is open). */
  beginEvening(id: number, there: Schemas['EveningBegin']): Promise<Evening> {
    return this.#request('POST', `/api/evenings/${id}/begin`, there);
  }

  /** Plans evenings, all or none: as rounds of `series`, or each on its
   * own. */
  planEvenings(series: number | null, evenings: EveningInput[]): Promise<Evening[]> {
    return this.#request('POST', '/api/evenings/plan', {
      series,
      evenings,
    } satisfies Schemas['EveningPlanning']);
  }

  /** Changes an evening, whole; one that began keeps its drivers and its
   * plan, which are then left out. */
  updateEvening(id: number, input: EveningInput): Promise<Evening> {
    return this.#request('PUT', `/api/evenings/${id}`, input);
  }

  /** Cancels a planned evening, or lets it take place after all. */
  cancelEvening(id: number, cancelled: boolean): Promise<Evening> {
    return this.#request('PUT', `/api/evenings/${id}/cancelled`, {
      cancelled,
    } satisfies Schemas['EveningCancelled']);
  }

  /** Puts an evening into a series as a round, or takes it out (`null`),
   * and changes it to `evening` in the same step, all or nothing. */
  setEveningSeries(id: number, series: number | null, evening: EveningInput): Promise<Evening> {
    return this.#request('PUT', `/api/evenings/${id}/series`, {
      series,
      evening,
    } satisfies Schemas['EveningSeriesBody']);
  }

  /** Opens a closed evening again, to repeat `section` or drive those left
   * (only in setup, while no other is open). */
  reopenEvening(id: number, section: number | null = null): Promise<Evening> {
    return this.#request('POST', `/api/evenings/${id}/reopen`, {
      section,
    } satisfies Schemas['EveningReopen']);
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

  /** Who drives in a series, regularly. */
  setSeriesEntrants(id: number, entrants: EntrantInput[]): Promise<Series> {
    return this.#request('PUT', `/api/series/${id}/entrants`, {
      entrants,
    } satisfies Schemas['SeriesEntrants']);
  }

  /** What the evenings of a series drive, unless they have a plan of their
   * own. */
  setSeriesPlan(id: number, plan: EveningTemplateSection[]): Promise<Series> {
    return this.#request('PUT', `/api/series/${id}/plan`, {
      plan,
    } satisfies Schemas['SeriesPlan']);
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

  /** Makes the package that takes a series to another installation. */
  async seriesPackage(id: number): Promise<NamedFile> {
    const response = await this.#ask('POST', `/api/series/${id}/package`, {});
    if (!response.ok) return this.#answer(response);
    const name = fileNameOf(response) ?? `slotpilot-series-${id}.zip`;
    try {
      return { file: await response.blob(), name };
    } catch {
      // The connection was lost in the middle.
      throw new ApiError('network');
    }
  }

  /** Sends the package of a series another installation wrote; what it
   * holds and who of it is not known here. In setup only. */
  async uploadSeriesPackage(
    file: Blob,
    onsent: (bytes: number) => void,
    signal?: AbortSignal,
  ): Promise<SeriesPackageUpload> {
    let response: Response;
    try {
      const type = 'application/zip';
      response = await this.#sendFile(SERIES_PACKAGES_URL, file, onsent, signal, type);
    } catch {
      throw new ApiError('network');
    }
    return this.#answer(response);
  }

  /** What a package uploaded holds, with who is known here now. */
  seriesPackageUpload(id: string): Promise<SeriesPackageUpload> {
    return this.#request('GET', seriesPackagePath(id));
  }

  deleteSeriesPackage(id: string): Promise<void> {
    return this.#request('DELETE', seriesPackagePath(id));
  }

  /** What taking a package over with `choices` would change; changes
   * nothing. In setup only. */
  previewSeriesPackage(id: string, choices: SeriesPackageChoices): Promise<SeriesPackagePreview> {
    return this.#request('POST', `${seriesPackagePath(id)}/preview`, choices);
  }

  /** Takes a package over as the preview showed it, after a backup; in
   * setup only. */
  importSeriesPackage(
    id: string,
    order: Schemas['SeriesPackageOrder'],
  ): Promise<SeriesPackageImported> {
    return this.#request('POST', `${seriesPackagePath(id)}/import`, order);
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
  speak(language: string, voice: string | null, text: string): Promise<Blob> {
    const params = new URLSearchParams({ lang: language });
    if (voice !== null) params.set('voice', voice);
    params.set('text', text);
    return this.#speech(params);
  }

  /** `text` spoken by the entry `entry` of the speech table as a WAV file,
   * until `signal` breaks it off. Why it did not is the error's `code` and,
   * for `speech_failed`, its `details.reason` (`timeout`, `error`,
   * `paused`). */
  speakEntry({ entry, language, text, once, last }: EntryRequest, signal: AbortSignal) {
    const params = new URLSearchParams({ lang: language, entry, text });
    if (once) params.set('once', '1');
    if (last) params.set('last', '1');
    return this.#speech(params, signal);
  }

  async #speech(params: URLSearchParams, signal?: AbortSignal): Promise<Blob> {
    let response: Response;
    try {
      response = await this.#fetch(`/api/speech?${params}`, {
        method: 'GET',
        credentials: 'same-origin',
        signal,
      });
      if (response.ok) return await response.blob();
    } catch {
      throw new ApiError('network');
    }
    return this.#answer(response);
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

  /** What goes into the lap log. Administrators only. */
  lapLogSettings(): Promise<LapLogSettings> {
    return this.#request('GET', '/api/settings/lap-log');
  }

  /** Changes what goes into the lap log. Administrators only. */
  setLapLogSettings(settings: LapLogSettings): Promise<LapLogSettings> {
    return this.#request(
      'PUT',
      '/api/settings/lap-log',
      settings satisfies Schemas['LapLogSettings'],
    );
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

  /** How the last firmware update stands, of whichever device, and whether
   * that is `device` (`null`: the track profile's main device). */
  firmwareUpdate(device: string | null = null): Promise<FirmwareUpdate> {
    return this.#request('GET', withDevice('/api/controller/firmware', device));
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
   * connect to: whether it runs on a Raspberry Pi with its GPIO pins; and
   * the kinds of connection whose pins it can read (`readPins`). */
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

  /** The last search for Carrera Control Units over Bluetooth LE. */
  carreraCuSearch(): Promise<CarreraCuSearch> {
    return this.#request('GET', '/api/diagnostics/carrera-cu-ble');
  }

  /** Starts a search for Carrera Control Units over Bluetooth LE (a few
   * seconds); refused while a run is under way. */
  startCarreraCuSearch(): Promise<void> {
    return this.#request('POST', '/api/diagnostics/carrera-cu-ble');
  }

  /** The pins a device named when it was last connected, by its uid, by
   * the serial port it was seen on or as the device a track profile
   * connected to last; `null` if unknown. */
  knownPins(query: PinsQuery): Promise<KnownPins | null> {
    return this.#request('GET', `/api/diagnostics/pins?${new URLSearchParams(query)}`);
  }

  /** Asks a device for its inputs and outputs, `connection` as a track
   * profile names it, without configuring it. Administrators, in setup
   * only; it may take several seconds. A device that does not say is
   * refused with `device_not_read`, `details.reason` a code of
   * `controller.error.<code>`. */
  readPins(connection: TrackController): Promise<DevicePins> {
    return this.#request('POST', '/api/diagnostics/pins', {
      connection,
    } satisfies Schemas['PinsRead']);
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

  /** The formats data of another race program can be imported from. */
  importFormats(): Promise<SourceFormat[]> {
    return this.#request('GET', `${DATA_IMPORTS_URL}/formats`);
  }

  /** The imports made. */
  dataImports(): Promise<DataImport[]> {
    return this.#request('GET', DATA_IMPORTS_URL);
  }

  /** Begins sending the files of an import; in setup only. */
  createImportUpload(): Promise<ImportUpload> {
    return this.#request('POST', `${DATA_IMPORTS_URL}/uploads`);
  }

  importUpload(id: string): Promise<ImportUpload> {
    return this.#request('GET', uploadPath(id));
  }

  deleteImportUpload(id: string): Promise<void> {
    return this.#request('DELETE', uploadPath(id));
  }

  /** Adds a file or a ZIP archive to an upload, `name` with its folders;
   * `onsent` follows the bytes sent. */
  async addImportFile(
    id: string,
    name: string,
    file: Blob,
    onsent: (bytes: number) => void,
    signal?: AbortSignal,
  ): Promise<ImportUpload> {
    const url = `${uploadPath(id)}/files?name=${encodeURIComponent(name)}`;
    let response: Response;
    try {
      response = await this.#sendFile(url, file, onsent, signal);
    } catch {
      throw new ApiError('network');
    }
    return this.#answer(response);
  }

  /** What an upload holds, read as `format`. */
  importContent(id: string, format: string): Promise<SourceContent> {
    return this.#request('GET', `${uploadPath(id)}/formats/${encodeURIComponent(format)}`);
  }

  /** What an import with `choice` would do; changes nothing. */
  previewDataImport(
    id: string,
    format: string,
    choice: DataImportChoice,
  ): Promise<DataImportPreview> {
    return this.#request('POST', `${uploadPath(id)}/preview`, {
      format,
      choice,
    } satisfies Schemas['ImportOrder']);
  }

  /** Imports, after a backup; in setup only. */
  runDataImport(id: string, format: string, choice: DataImportChoice): Promise<DataImportDone> {
    return this.#request('POST', `${uploadPath(id)}/import`, {
      format,
      choice,
    } satisfies Schemas['ImportOrder']);
  }

  /** How far an import, or taking one back, got. */
  dataImportProgress(): Promise<DataImportProgress> {
    return this.#request('GET', `${DATA_IMPORTS_URL}/progress`);
  }

  /** What taking an import back would do. */
  previewUndoDataImport(id: number): Promise<DataImportReport> {
    return this.#request('GET', `${DATA_IMPORTS_URL}/${id}/undo`);
  }

  /** Takes an import back; in setup only. */
  undoDataImport(id: number): Promise<DataImportReport> {
    return this.#request('POST', `${DATA_IMPORTS_URL}/${id}/undo`);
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
    return this.#answer(await this.#ask(method, url, extra));
  }

  async #ask(method: string, url: string, extra: RequestInit): Promise<Response> {
    // The session cookie goes along on its own: same origin.
    const init: RequestInit = { method, ...extra, credentials: 'same-origin' };
    try {
      return await this.#fetch(url, init);
    } catch {
      throw new ApiError('network');
    }
  }

  async #answer<T>(response: Response): Promise<T> {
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
