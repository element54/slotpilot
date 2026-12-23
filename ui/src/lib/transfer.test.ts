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
  carNames,
  driverClashes,
  firstChoices,
  importDecisions,
  takenDrivers,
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
  it('of cars are recognised by format and version', () => {
    const cars = { format: 'slotpilot.cars', version: 1, cars: [{ name: ' GT3  Cup' }] };
    expect(carNames(cars)).toEqual(['GT3 Cup']);
    expect(carNames({ ...cars, format: 'slotpilot.drivers' })).toBe(null);
    expect(carNames({ ...cars, version: 2 })).toBe(null);
    expect(carNames({ ...cars, cars: 'x' })).toBe(null);
    expect(carNames(null)).toBe(null);
  });

  it('of drivers ask about who is here or may be', () => {
    const known = (id: number) => ({
      id,
      name: 'Jonas Keller',
      short_name: 'KEL',
      birth_date: null,
    });
    const entry = (index: number, match: 'new' | 'same' | 'open', ids: number[]) => ({
      index,
      name: 'Jonas Keller',
      short_name: 'KEL',
      birth_date: '1987-05-03',
      match,
      drivers: ids.map(known),
    });
    const clashes = driverClashes([
      entry(0, 'new', []),
      entry(1, 'same', [4]),
      entry(2, 'open', [5, 6]),
      entry(3, 'open', [5]),
    ]);
    expect(clashes.map((clash) => clash.key)).toEqual(['1', '2', '3']);
    // Nobody is guessed: the open ones begin without a choice.
    const first = firstChoices(clashes);
    expect(first).toEqual({ 1: 'skip' });
    const choices = { ...first, 1: 'replace', 2: 'driver:6', 3: 'create' } as const;
    expect(takenDrivers(clashes, choices, '3')).toEqual([4, 6]);
    expect(takenDrivers(clashes, choices, '2')).toEqual([4]);
    expect(importDecisions(clashes, choices)).toEqual([
      { index: 1, action: 'replace', driver: 4 },
      { index: 2, action: 'replace', driver: 6 },
      { index: 3, action: 'create' },
    ]);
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
