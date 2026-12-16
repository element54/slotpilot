import { describe, expect, it } from 'vitest';
import {
  BACKUP_TABS,
  WEEKDAYS,
  backupFileUrl,
  backupNoticeKey,
  failureKey,
  settingsProblem,
  weekdayName,
} from './backup';
import type { AutoBackupSettings } from './api';

const settings: AutoBackupSettings = {
  schedule: 'daily',
  weekday: 'monday',
  time: '03:00',
  after_race: false,
  voices: false,
  target: null,
  keep: 10,
};

describe('settingsProblem', () => {
  it('takes the defaults', () => {
    expect(settingsProblem(settings)).toBeNull();
  });

  it('wants the time as HH:MM', () => {
    for (const time of ['3:00', '24:00', '12:60', '', 'ab:cd']) {
      expect(settingsProblem({ ...settings, time })).toBe('time');
    }
    expect(settingsProblem({ ...settings, time: '23:59' })).toBeNull();
  });

  it('keeps 1 to 1000 backups', () => {
    expect(settingsProblem({ ...settings, keep: 0 })).toBe('keep');
    expect(settingsProblem({ ...settings, keep: 1001 })).toBe('keep');
    expect(settingsProblem({ ...settings, keep: 2.5 })).toBe('keep');
    expect(settingsProblem({ ...settings, keep: 1000 })).toBeNull();
  });

  it('wants a folder as a full path, or none for the data folder', () => {
    for (const target of ['/mnt/nas', '\\\\nas\\backup', 'E:\\Backup', 'D:/Backup', '  ']) {
      expect(settingsProblem({ ...settings, target })).toBeNull();
    }
    for (const target of ['backup', './backup', 'nas\\backup']) {
      expect(settingsProblem({ ...settings, target })).toBe('target');
    }
  });
});

describe('weekdayName', () => {
  it('names every weekday in the language, Monday first', () => {
    expect(WEEKDAYS[0]).toBe('monday');
    expect(weekdayName('monday', 'de')).toBe('Montag');
    expect(weekdayName('sunday', 'en')).toBe('Sunday');
  });
});

describe('texts', () => {
  it('has one for each notice and failure', () => {
    expect(backupNoticeKey('failed')).toBe('backup.notice.failed');
    expect(backupNoticeKey('outdated')).toBe('backup.notice.outdated');
    expect(failureKey('target_missing')).toBe('backup.failure.target_missing');
    expect(failureKey('write_failed')).toBe('backup.failure.write_failed');
  });
});

describe('backupFileUrl', () => {
  it('names the file in the path', () => {
    expect(backupFileUrl('slotpilot-auto-20261214T030000Z.zip')).toBe(
      '/api/backup/files/slotpilot-auto-20261214T030000Z.zip',
    );
  });
});

describe('BACKUP_TABS', () => {
  it('opens on automatic backups, then backing up and restoring', () => {
    expect(BACKUP_TABS).toEqual(['auto', 'download', 'restore']);
  });
});
