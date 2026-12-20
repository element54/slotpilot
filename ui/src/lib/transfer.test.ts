import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  allChoices,
  backupState,
  DOWNLOAD_KEPT_MS,
  downloadText,
  downloadUrl,
  importError,
  planProfileImport,
  profileIdFromFileName,
  replaceList,
  rosterClashes,
  rosterNames,
  sameName,
} from './transfer';

describe('names that clash', () => {
  it('ignores case and extra spaces', () => {
    expect(sameName(' Anna  Berg ', 'anna berg')).toBe(true);
    expect(sameName('Anna', 'Anna B')).toBe(false);
  });
});

describe('profile files', () => {
  it('take their id from the file name', () => {
    expect(profileIdFromFileName('club-sprint.json')).toBe('club-sprint');
    expect(profileIdFromFileName('Club Sprint.JSON')).toBe('Club Sprint');
    expect(profileIdFromFileName('a/b:c*.json')).toBe('a-b-c-');
    expect(profileIdFromFileName('..hidden.json')).toBe('hidden');
    expect(profileIdFromFileName('trailing. .json')).toBe('trailing');
    expect(profileIdFromFileName('.json')).toBe(null);
  });

  const existing = [
    { id: 'standard', profile: { name: 'Standard track' } },
    { id: 'club', profile: { name: 'Club track' } },
  ];

  it('are new if neither id nor name exists', () => {
    expect(planProfileImport('home.json', { name: 'Home' }, existing)).toEqual({
      id: 'home',
      name: 'Home',
      clash: null,
    });
  });

  it('clash with a profile of the same id, else of the same name', () => {
    expect(planProfileImport('club.json', { name: 'Other' }, existing)).toEqual({
      id: 'club',
      name: 'Other',
      clash: 'club',
    });
    // Replacing goes to the profile with that name, under its id.
    expect(planProfileImport('copy.json', { name: ' club TRACK' }, existing)).toEqual({
      id: 'copy',
      name: ' club TRACK',
      clash: 'club',
    });
  });

  it('without a usable file name get a fixed id', () => {
    expect(planProfileImport('.json', { name: 'Home' }, existing).id).toBe('imported');
  });

  it('refused stay said after the others are imported', () => {
    const refused = 'Not a profile file of this kind: a.txt';
    expect(importError(null, '1 profile imported.', null)).toBeNull();
    expect(importError(null, '1 profile imported.', refused)).toBe(
      '1 profile imported. Not a profile file of this kind: a.txt',
    );
    expect(importError('Not allowed.', '0 profiles imported.', refused)).toBe(
      'Not allowed. Not a profile file of this kind: a.txt',
    );
    expect(importError('Not allowed.', '0 profiles imported.', null)).toBe('Not allowed.');
  });
});

describe('roster files', () => {
  const drivers = {
    format: 'slotpilot.drivers',
    version: 2,
    drivers: [
      { first_name: 'Anna', last_name: 'Berg', short_name: 'ANN' },
      { first_name: 'Bert', last_name: null, short_name: 'BER' },
      { first_name: 'Cleo', short_name: 'CLE' },
    ],
  };
  const cars = { format: 'slotpilot.cars', version: 1, cars: [{ name: 'GT3' }] };

  it('are recognised by kind, format and version', () => {
    expect(rosterNames('drivers', drivers)).toEqual(['Anna Berg', 'Bert', 'Cleo']);
    expect(rosterNames('cars', cars)).toEqual(['GT3']);
    expect(rosterNames('cars', drivers)).toBe(null);
    expect(rosterNames('drivers', cars)).toBe(null);
    expect(rosterNames('drivers', { ...drivers, format: 'slotpilot.roster', cars: [] })).toBe(null);
    expect(rosterNames('drivers', { ...drivers, version: 3 })).toBe(null);
    expect(rosterNames('cars', { ...cars, version: 2 })).toBe(null);
    expect(rosterNames('drivers', { ...drivers, drivers: 'x' })).toBe(null);
    expect(rosterNames('drivers', null)).toBe(null);
  });

  it('of drivers with one name each are still read', () => {
    const old = {
      format: 'slotpilot.drivers',
      version: 1,
      drivers: [{ name: ' Anna  Berg', short_name: 'ANN' }],
    };
    expect(rosterNames('drivers', old)).toEqual(['Anna Berg']);
  });

  it('clash where one of that name exists', () => {
    const clashes = rosterClashes(['Anna', 'Bert', 'anna'], [{ name: 'ANNA ' }]);
    expect(clashes).toEqual([{ key: 'anna', name: 'Anna' }]);
  });

  it('send the names to replace; the rest is skipped', () => {
    const clashes = rosterClashes(['Anna', 'Bert'], [{ name: 'Anna' }, { name: 'Bert' }]);
    const choices = { ...allChoices(clashes, 'skip'), bert: 'replace' as const };
    expect(replaceList(clashes, choices)).toEqual(['Bert']);
    expect(replaceList(clashes, allChoices(clashes, 'replace'))).toEqual(['Anna', 'Bert']);
  });
});

describe('restoring a backup', () => {
  it('needs a file, the confirmation and setup', () => {
    expect(backupState({ file: true, confirmed: true, inSetup: true, busy: false })).toBe('ready');
    expect(backupState({ file: false, confirmed: true, inSetup: true, busy: false })).toBe(
      'no_file',
    );
    expect(backupState({ file: true, confirmed: false, inSetup: true, busy: false })).toBe(
      'unconfirmed',
    );
    expect(backupState({ file: true, confirmed: true, inSetup: false, busy: false })).toBe(
      'not_in_setup',
    );
    expect(backupState({ file: true, confirmed: true, inSetup: true, busy: true })).toBe('busy');
  });
});

describe('downloads', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  function fakeLink() {
    const link = { href: '', download: '', click: vi.fn() };
    vi.stubGlobal('document', { createElement: vi.fn(() => link) });
    return link;
  }

  it('downloads a link under a file name', () => {
    const link = fakeLink();
    downloadUrl('/api/backups/a.zip', 'a.zip');
    expect(link).toMatchObject({ href: '/api/backups/a.zip', download: 'a.zip' });
    expect(link.click).toHaveBeenCalledTimes(1);
  });

  it('keeps a text offered for download until the browser has read it', () => {
    vi.useFakeTimers();
    const link = fakeLink();
    const revokeObjectURL = vi.fn();
    vi.stubGlobal('URL', { createObjectURL: vi.fn(() => 'blob:1'), revokeObjectURL });
    downloadText('log.txt', 'hello', 'text/plain');
    expect(link).toMatchObject({ href: 'blob:1', download: 'log.txt' });
    expect(link.click).toHaveBeenCalledTimes(1);
    expect(revokeObjectURL).not.toHaveBeenCalled();
    vi.advanceTimersByTime(DOWNLOAD_KEPT_MS);
    expect(revokeObjectURL).toHaveBeenCalledWith('blob:1');
  });
});
