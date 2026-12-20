// The service itself: backups, its state, log, restart and stop, and what
// it is built from.

import { licenseEntries, type LicenseEntry } from '../about';
import type { Schemas } from './schemas';
import { SettingsApi } from './settings';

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

/** A line of the service's log. */
export type ServiceLogLine = Schemas['ServiceLogLine'];

/** Where administrators download the service's last log lines. */
export const SERVICE_LOG_URL = '/api/service/log.txt';

export class ServiceApi extends SettingsApi {
  /** Replaces everything with the backup `file` (administrators, in setup
   * only). The login may end with it. */
  restoreBackup(file: Blob): Promise<Restored> {
    return this.send('POST', '/api/backup/restore', {
      headers: { 'Content-Type': 'application/zip' },
      body: file,
    });
  }

  /** Automatic backups with the service's backup files (administrators). */
  autoBackups(): Promise<AutoBackupOverview> {
    return this.request('GET', '/api/backup/auto');
  }

  /** Changes the settings of automatic backups (administrators). */
  setAutoBackups(settings: AutoBackupSettings): Promise<AutoBackupOverview> {
    return this.request('PUT', '/api/backup/auto', settings satisfies AutoBackupSettings);
  }

  /** Makes an automatic backup at once; whether it worked is in the answer. */
  runAutoBackup(): Promise<AutoBackupOverview> {
    return this.request('POST', '/api/backup/auto/run');
  }

  /** Replaces everything with the service's backup file `name`
   * (administrators, in setup only). The login may end with it. */
  restoreBackupFile(name: string): Promise<Restored> {
    return this.request('POST', `/api/backup/files/${encodeURIComponent(name)}/restore`);
  }

  /** How the service runs (administrators). */
  serviceStatus(): Promise<ServiceStatus> {
    return this.request('GET', '/api/service');
  }

  /** The service's last log lines, the oldest first (administrators). */
  async serviceLog(): Promise<ServiceLogLine[]> {
    const log: Schemas['ServiceLog'] = await this.request('GET', '/api/service/log');
    return log.lines;
  }

  /** Asks the service to restart; it answers before it goes. */
  restartService(): Promise<void> {
    return this.request('POST', '/api/service/restart');
  }

  /** Asks the service to stop; it answers before it goes. */
  stopService(): Promise<void> {
    return this.request('POST', '/api/service/stop');
  }

  /** The service's version and source; needs no login. */
  about(): Promise<Schemas['About']> {
    return this.request('GET', '/api/about');
  }

  /** The licences of the crates the service is linked with; needs no
   * login. */
  async serviceLicenses(): Promise<LicenseEntry[]> {
    return licenseEntries(await this.request('GET', '/api/about/licenses'));
  }

  /** The licences of what the browser UI bundles, written next to it when
   * it was built; none if the UI was not built (as in development). */
  async uiLicenses(): Promise<LicenseEntry[]> {
    return licenseEntries(await this.request('GET', '/licenses.json').catch(() => null));
  }
}
