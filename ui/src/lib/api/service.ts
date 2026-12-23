// The service itself: backups, its state, log, restart and stop, and what
// it is built from.

import { licenseEntries, type LicenseEntry } from '../about';
import type { Schemas } from './schemas';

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

/** How the service runs, for the service page. */
export type ServiceStatus = Schemas['ServiceStatus'];

/** What the check for a new version found. */
export type UpdateCheck = Schemas['UpdateCheck'];
export type UpdatePackage = Schemas['UpdatePackage'];

/** A line of the service's log. */
export type ServiceLogLine = Schemas['ServiceLogLine'];

/** Where administrators download the service's last log lines. */
export const SERVICE_LOG_URL = '/api/service/log.txt';

/** Where administrators download the diagnostics package for a bug report;
 * names and addresses in it become placeholders if `replaceNames`. */
export const diagnosticsUrl = (replaceNames: boolean): string =>
  `/api/service/diagnostics?replace_names=${replaceNames}`;
