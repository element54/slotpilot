// The backup page's tabs, automatic backups on it and race control's
// notice about them. Mirrors the checks of the service's `AutoBackupSettings::checked`
// (crates/slotpilot-store/src/auto_backup.rs).
import { limits } from './limits';
import type { AutoBackupSettings, BackupFailureKind, BackupNotice } from './api';
import type { MessageKey } from './i18n';

/** The tabs of the backup page, in order; the first shows when it opens. */
export const BACKUP_TABS = ['auto', 'download', 'restore'] as const;
export type BackupTab = (typeof BACKUP_TABS)[number];

/** The weekdays in the order the page offers them. */
export const WEEKDAYS = [
  'monday',
  'tuesday',
  'wednesday',
  'thursday',
  'friday',
  'saturday',
  'sunday',
] as const satisfies readonly AutoBackupSettings['weekday'][];

/** The most automatic backups that may be kept. */
export const MAX_KEEP = limits.auto_backups_kept;

/** The weekday's name in `language`. */
export function weekdayName(day: AutoBackupSettings['weekday'], language: string): string {
  // 2024-01-01 was a Monday.
  const date = new Date(Date.UTC(2024, 0, 1 + WEEKDAYS.indexOf(day), 12));
  return new Intl.DateTimeFormat(language, { weekday: 'long', timeZone: 'UTC' }).format(date);
}

/** Whether `path` is a full path on any system: `/…`, `C:\…` or `\\server\…`. */
function absolute(path: string): boolean {
  return path.startsWith('/') || /^[A-Za-z]:[\\/]/.test(path) || path.startsWith('\\\\');
}

/** What keeps the service from taking the settings, if anything. */
export function settingsProblem(settings: AutoBackupSettings): 'time' | 'keep' | 'target' | null {
  const time = /^(\d\d):(\d\d)$/.exec(settings.time);
  if (!time || Number(time[1]) > 23 || Number(time[2]) > 59) return 'time';
  if (!Number.isInteger(settings.keep) || settings.keep < 1 || settings.keep > MAX_KEEP) {
    return 'keep';
  }
  const target = settings.target?.trim() ?? '';
  if (target !== '' && !absolute(target)) return 'target';
  return null;
}

/** What race control is told. */
export function backupNoticeKey(notice: BackupNotice): MessageKey {
  return `backup.notice.${notice}`;
}

/** Why an automatic backup failed. */
export function failureKey(kind: BackupFailureKind): MessageKey {
  return `backup.failure.${kind}`;
}

/** Where a backup file of the service is downloaded. */
export function backupFileUrl(name: string): string {
  return `/api/backup/files/${encodeURIComponent(name)}`;
}
