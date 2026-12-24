// The JSON HTTP API of the SlotPilot service: a method per request the UI
// makes. The types of what goes over the wire come from the service's
// OpenAPI specification (`api-types.ts`, made by `pnpm gen:api` from
// schemas/openapi.json); the names here are aliases of them, kept for the
// rest of the UI.
//
// Each area of the API is a module of this folder; this index exports
// what the rest of the UI uses.

export { Api } from './client';
export { ApiError, ERRORS_URL, problemCode } from './errors';
export type { ProblemDetails } from './errors';
export { apiErrorText, failureText, loginMayHaveChanged } from './errorText';
export { MAX_KEEP_DAYS, MIN_PASSWORD_CHARS, roles } from './users';
export type {
  ApiToken,
  CommandButton,
  CommandGiver,
  CommandLogEntry,
  CommandLogPage,
  CommandRun,
  LoggedCommand,
  Me,
  NewApiToken,
  Role,
  User,
} from './users';
export { MAX_PHOTO_BYTES, rosterExportUrl } from './roster';
export type {
  Car,
  CarInput,
  Driver,
  DriverImportDecision,
  DriverImportEntry,
  DriverInput,
  GuestSignup,
  ImportCounts,
  SignedUp,
  Signup,
  SignupCar,
  SignupCarChoice,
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
export { qrUrl } from './displays';
export type {
  DisplayAddress,
  Highlight,
  NoDisplayAddress,
  PodiumPlace,
  Preset,
  PreviewSample,
  PreviewScene,
  RecentResult,
  SignupSlide,
  SlideChoice,
  SlideImage,
  SlideKind,
  SlideSeries,
  Slideshow,
  SlideshowSettings,
} from './displays';
export { resultEventsUrl, resultExportUrl, resultTimingUrl } from './results';
export type {
  CertificateSettings,
  CertificateTexts,
  EntryConsistency,
  GhostLap,
  GhostLaps,
  GivePenalty,
  LiveRun,
  MakeCorrection,
  PassStatus,
  RaceResult,
  RecordLap,
  ResultCorrection,
  ResultCorrectionKind,
  ResultDriver,
  ResultEntry,
  ResultEvent,
  ResultHeat,
  ResultKind,
  ResultLength,
  ResultPenalty,
  ResultPenaltyKind,
  ResultProfile,
  ResultSummary,
  RunName,
  SavedResult,
  TrackRecords,
} from './results';
export type {
  CarStatistics,
  DriverStatistics,
  Duel,
  StatisticsBestLap,
  StatisticsCarRow,
  StatisticsDriverRow,
  StatisticsFigures,
  StatisticsLapPoint,
  StatisticsOverview,
  StatisticsRange,
  StatisticsSpreadPoint,
  StatisticsTeamRow,
  TeamStatistics,
} from './statistics';
export { eveningExportUrl } from './evenings';
export type {
  Evening,
  EveningCell,
  EveningDetail,
  EveningOverview,
  EveningRow,
  EveningSection,
  EveningSectionStatus,
  EveningTemplate,
  EveningTemplateInput,
  EveningTemplateSection,
  SectionKind,
} from './evenings';
export { seriesExportUrl } from './series';
export type {
  ImportDriver,
  ImportDriverChoice,
  ImportPreview,
  PointsScheme,
  PointsSchemes,
  RoundSlot,
  SchemeTemplate,
  Series,
  SeriesCell,
  SeriesChoice,
  SeriesDetail,
  SeriesImported,
  SeriesInput,
  SeriesKind,
  SeriesResult,
  SeriesRound,
  SeriesRoundInput,
  SeriesRow,
  SeriesTable,
  TieBreak,
} from './series';
export { extensionExportUrl, partPath } from './extensions';
export type {
  ApprovalWithdrawn,
  Extension,
  ExtensionApproval,
  ExtensionCounts,
  ExtensionEnabled,
  ExtensionList,
  ExtensionPart,
  ExtensionProblem,
  PackageTarget,
  Plugin,
  PluginBlockEntry,
  PluginLogEntry,
  PluginLogReport,
  PluginRole,
  PluginSettingValues,
  PluginViewEntry,
  RemovedPart,
  UploadedExtension,
  ViewPlugin,
} from './extensions';
export type {
  Appearance,
  ChosenThemes,
  NewTheme,
  Theme,
  ThemeChange,
  ThemeFont,
  ThemeFontChange,
  ThemeFontSlot,
  ThemeFontStyle,
  ThemeFontUpload,
  ThemeSlot,
  ThemeSummary,
} from './themes';
export type {
  CertificateBox,
  CertificateDesignChange,
  CertificateDesignDetail,
  CertificateDesignSummary,
  CertificateField,
  CertificateFieldFont,
  CertificateFieldKind,
  CertificateFont,
  CertificateLayout,
  CertificatePage,
  CertificatePerValue,
  CertificateShadow,
  CertificateTextStyle,
  CertificateValuesStyle,
  NewCertificateDesign,
} from './certificateDesigns';
export type {
  LayoutChange,
  LayoutDetail,
  LayoutSummary,
  LayoutVariantName,
  NewLayout,
  ViewPackages,
} from './layouts';
export { voicesFor } from './speech';
export type {
  CatalogVoice,
  InstalledVoice,
  InstalledVoices,
  PrepareItem,
  SpeechCache,
  SpeechChoice,
  SpeechSettingsReply,
  Voice,
  VoiceDownload,
} from './speech';
export {
  MAX_OUTLIER_PERCENT,
  MAX_SESSION_LIFETIME_H,
  MIN_OUTLIER_PERCENT,
  MIN_SESSION_LIFETIME_H,
} from './settings';
export type {
  BrowserSettings,
  BrowserTarget,
  DisplayAddressInput,
  DisplayAddressSettings,
  PrintSettings,
  LapLogSettings,
  ResultSettings,
  Settings,
} from './settings';
export { BACKUP_URL, SERVICE_LOG_URL, diagnosticsUrl } from './service';
export type {
  AutoBackupOverview,
  AutoBackupSettings,
  BackupFailureKind,
  BackupFile,
  BackupNotice,
  Restored,
  ServiceLogLine,
  ServiceStatus,
  UpdateCheck,
  UpdatePackage,
} from './service';
export { withDevice } from './controllers';
export type {
  BleDevice,
  BleSearch,
  CarreraCuSearch,
  ConnectorLogEntry,
  ConnectorTestSpec,
  ConnectorTestStatus,
  ControllerDevice,
  ControllerKind,
  ControllerPage,
  ControllerSetting,
  DeviceDiagnostics,
  DisplayLatency,
  FirmwareCheck,
  FirmwareUpdate,
  FoundDevice,
  KnownPins,
  Lamp,
  OsrpDevice,
  SerialPort,
  ServiceHost,
  TrackController,
  TrackDiagnostics,
  Transport,
  UsbDevice,
} from './controllers';
