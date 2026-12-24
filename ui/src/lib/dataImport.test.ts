import { describe, expect, it } from 'vitest';
import type {
  DataImportStatus,
  NameTarget,
  SourceContent,
  SourceFormat,
  SourceName,
  SourceRace,
  SourceTrack,
} from './api';
import {
  archiveOf,
  changesNothing,
  choiceOf,
  choiceProblem,
  fileNames,
  fittingDraft,
  formatsOf,
  kindsOffered,
  lapTimeMs,
  namesToJoin,
  nameSource,
  namesToMap,
  newDraft,
  parseDraft,
  racesByYear,
  raceTaken,
  reportRows,
  sourceFolders,
  stepsOf,
  takeRaces,
  tooLarge,
  trackTarget,
  tracksToMap,
  withFormat,
  type Draft,
} from './dataImport';
import { limits } from './limits';

// Two formats made up here: the page knows none.
const single: SourceFormat = {
  id: 'one',
  name: 'Club log (one file)',
  older_versions: false,
  folder: 'C:\\Club',
  files: [
    { name: 'clubdata', with: null },
    { name: 'clubstats', with: null },
  ],
  preview: true,
  delivers: ['names', 'tracks', 'races', 'laps', 'series'],
};
const paired: SourceFormat = {
  ...single,
  id: 'two',
  files: [
    { name: 'Drivers.TB', with: 'Drivers.TX' },
    { name: 'Races.TB', with: null },
  ],
};
const blind: SourceFormat = { ...single, id: 'three', preview: false };

const file = (path: string, size = 1) => {
  const made = { name: path.split('/').pop() ?? '', size };
  return { ...made, webkitRelativePath: path.includes('/') ? path : '' } as unknown as File;
};

const name = (key: string, proposal: NameTarget = { as: 'driver' }, known = false): SourceName => ({
  key,
  name: key.toUpperCase(),
  full_name: null,
  listed: true,
  starts: 1,
  laps: 10,
  first_day: '2020-01-01',
  last_day: '2021-01-01',
  looks_like: 'driver',
  hints: [],
  proposal,
  known,
});

const track = (key: string, proposal: SourceTrack['proposal'] = { as: 'new' }): SourceTrack => ({
  key,
  name: key,
  listed: true,
  kind: 'analog',
  lanes: 4,
  lap_length_mm: 12_000,
  min_lap_ms: 2500,
  races: 3,
  laps: 100,
  clear: true,
  inputs: [],
  outputs: [],
  proposal,
});

const race = (key: string, day: string, status: DataImportStatus = 'new'): SourceRace => ({
  key,
  started_at: `${day}T20:00:00`,
  track: 'Ring',
  kinds: ['race'],
  names: ['ann'],
  laps: 30,
  with_laps: true,
  status,
});

const content: SourceContent = {
  zone: 'Europe/Berlin',
  first_day: '2019-01-01',
  last_day: '2024-01-01',
  names: [name('ann'), name('bob', { as: 'driver' }, true), name('crew', { as: 'team' })],
  tracks: [track('ring'), track('oval', { as: 'name_only' })],
  not_taken: [],
  warnings: [],
};

const draft = (change: Partial<Draft> = {}): Draft => ({
  ...withFormat(newDraft(), single),
  ...change,
});

describe('the steps', () => {
  it('leave the mapping out without a preview', () => {
    expect(stepsOf(null)).toHaveLength(5);
    expect(stepsOf(blind)).toEqual(['format', 'source', 'choice', 'summary']);
  });

  it('start with every kind but race series', () => {
    expect(draft().kinds).toEqual(['names', 'tracks', 'races', 'laps']);
    expect(kindsOffered(single)).not.toContain('series');
    // Without a mapping there is no other place to ask for them.
    expect(kindsOffered(blind)).toContain('series');
  });

  it('keep what was chosen when the format changes, but not the files', () => {
    const before = draft({ upload: 'u', sent: 'x', from: '2020-01-01', without: ['r'] });
    expect(withFormat(before, single)).toBe(before);
    expect(withFormat(before, paired)).toMatchObject({
      format: 'two',
      upload: null,
      from: '2020-01-01',
      without: ['r'],
    });
  });
});

describe('a stored draft', () => {
  it('comes back as it was', () => {
    const kept = draft({ step: 'names', upload: 'u', names: { ann: { as: 'team' } }, before: [1] });
    expect(parseDraft(JSON.stringify(kept))).toEqual(kept);
  });

  it('is a new one if it cannot be read', () => {
    const broken = [null, '', '3', '{}', JSON.stringify({ ...newDraft(), step: 'nowhere' })];
    broken.push(JSON.stringify({ ...newDraft(), kinds: 'races' }));
    broken.push(JSON.stringify({ ...newDraft(), names: [] }), JSON.stringify([]));
    for (const stored of broken) expect(parseDraft(stored)).toEqual(newDraft());
  });

  it('loses what other files do not have', () => {
    const kept = fittingDraft(
      draft({
        drivers: ['ann', 'gone'],
        names: { ann: { as: 'same_as', name: 'gone' }, bob: { as: 'team' }, gone: { as: 'team' } },
        tracks: { ring: { as: 'name_only' }, gone: { as: 'new' } },
        records: { gone: '5' },
      }),
      content,
    );
    expect(kept.drivers).toEqual(['ann']);
    expect(kept.names).toEqual({ bob: { as: 'team' } });
    expect(kept.tracks).toEqual({ ring: { as: 'name_only' } });
    expect(kept.records).toEqual({});
  });
});

describe('the files to send', () => {
  it('are only those the format names, whatever their case', () => {
    const files = ['Club/ClubData', 'Club/CLUBSTATS', 'Club/skin.png', 'Club/clubdata.bak'];
    const [folder, ...others] = sourceFolders(
      single,
      files.map((path) => file(path, 5)),
    );
    expect(others).toEqual([]);
    expect(folder.folder).toBe('Club');
    expect(folder.files.map((f) => f.name)).toEqual(['ClubData', 'CLUBSTATS']);
    expect(folder.bytes).toBe(10);
  });

  it('take along what belongs to one, and a journal beside it', () => {
    const names = ['drivers.tb', 'DRIVERS.TX', 'Races.TB-journal', 'races.tx'];
    const [folder] = sourceFolders(
      paired,
      names.map((path) => file(path)),
    );
    expect(folder.folder).toBe('');
    expect(folder.files.map((f) => f.name)).toEqual([
      'drivers.tb',
      'DRIVERS.TX',
      'Races.TB-journal',
    ]);
    // Alone neither says anything.
    expect(sourceFolders(paired, [file('Drivers.TX'), file('Races.TB-wal')])).toEqual([]);
  });

  it('stay apart by folder, the fullest first', () => {
    const files = ['c/backup/clubdata', 'c/clubdata', 'c/clubstats'].map((path) => file(path));
    expect(sourceFolders(single, files).map(({ folder }) => folder)).toEqual(['c', 'c/backup']);
  });

  it('show which formats a folder has', () => {
    const files = [file('c/clubdata'), file('c/old/Races.TB')];
    expect(formatsOf([single, paired], files)).toEqual([single, paired]);
    expect(formatsOf([single, paired], [file('c/old/Races.TB')])).toEqual([paired]);
  });

  it('are an archive if it is the only one', () => {
    expect(archiveOf([file('Club.ZIP')])).not.toBeNull();
    expect(archiveOf([file('a.zip'), file('b.zip')])).toBeNull();
    expect(archiveOf([file('clubdata')])).toBeNull();
  });

  it('are held to the limits of the service', () => {
    const most = limits.import_file_bytes;
    expect(tooLarge([file('clubdata', most)])).toBe(false);
    expect(tooLarge([file('clubdata', most + 1)])).toBe(true);
    // An archive may have as much as all files together.
    expect(tooLarge([file('a.zip', most + 1)])).toBe(false);
    expect(tooLarge([file('a.zip', limits.import_total_bytes + 1)])).toBe(true);
    expect(tooLarge([file('a', most), file('b', most), file('c', most)])).toBe(true);
  });
});

describe('the races', () => {
  const races = [
    race('a', '2020-05-01'),
    race('b', '2022-05-01', 'deleted'),
    race('c', '2020-07-01'),
  ];

  it('are listed by year, the latest first', () => {
    const years = racesByYear(races, '', () => '');
    expect(years.map(({ year }) => year)).toEqual(['2022', '2020']);
    expect(years[1].races.map(({ key }) => key)).toEqual(['c', 'a']);
  });

  it('are found by every word', () => {
    const text = (of: SourceRace) => `${of.started_at} Ann Ring`;
    expect(racesByYear(races, ' ann  2020-07 ', text).flatMap((year) => year.races)).toEqual([
      races[2],
    ]);
    expect(racesByYear(races, 'ann bob', text)).toEqual([]);
  });

  it('are taken unless unticked or deleted here', () => {
    const taken = (of: Draft) =>
      races
        .filter((each) => raceTaken(each, new Set(of.without), new Set(of.again)))
        .map(({ key }) => key);
    expect(taken(draft())).toEqual(['a', 'c']);
    const none = takeRaces(draft(), races, false);
    expect(taken(none)).toEqual([]);
    expect(none.again).toEqual([]);
    expect(none.without).toEqual(['a', 'c']);
    const all = takeRaces(none, races, true);
    expect(taken(all)).toEqual(['a', 'b', 'c']);
    expect(all).toMatchObject({ without: [], again: ['b'] });
  });

  it('stay deleted when one asked for again is unticked', () => {
    // The preview calls it new once it is to come back.
    const back = race('b', '2022-05-01', 'new');
    expect(takeRaces(draft({ again: ['b'] }), [back], false)).toMatchObject({
      without: [],
      again: [],
    });
  });
});

describe('names and tracks', () => {
  it('say where their target comes from', () => {
    const chosen = draft({ names: { ann: { as: 'team' } } });
    const [ann, bob, crew] = content.names;
    expect([ann, bob, crew].map((each) => nameSource(chosen, each))).toEqual([
      'chosen',
      'known',
      'guessed',
    ]);
  });

  it('are never the same as each other in a circle', () => {
    const [ann, bob, crew] = content.names;
    const of = draft({ names: { ann: { as: 'same_as', name: 'bob' } } });
    expect(namesToJoin(of, content.names, crew)).toEqual([bob]);
    expect(namesToJoin(of, content.names, ann)).toEqual([bob, crew]);
    // Another name is the same as this one already.
    expect(namesToJoin(of, content.names, bob)).toEqual([]);
  });

  it('are mapped if the choice has them, or whom they are is still open', () => {
    const open = draft({ names: { bob: { as: 'same_as', name: '' } } });
    const keys = (of: Draft) => namesToMap(of, content.names, ['ann']).map(({ key }) => key);
    expect(keys(draft())).toEqual(['ann']);
    expect(keys(open)).toEqual(['ann', 'bob']);
    expect(choiceProblem(open, content)).toBe('target');
    const driver = draft({ names: { bob: { as: 'existing_driver', driver: 0 } } });
    expect(choiceProblem(driver, content)).toBe('target');
  });

  it('make no track without the kind', () => {
    const [ring] = content.tracks;
    expect(trackTarget(draft(), ring)).toEqual({ as: 'new' });
    expect(trackTarget(draft({ kinds: ['races'] }), ring)).toEqual({ as: 'name_only' });
  });

  it('leave out tracks nobody used and nothing can be made of', () => {
    const unused = { ...track('example'), races: 0, laps: 0 };
    const vague = { ...unused, clear: false };
    expect(tracksToMap([...content.tracks, unused, vague])).toEqual([...content.tracks, unused]);
  });

  it('read a lap time with a comma or a point', () => {
    expect(['5', '5,5', ' 4.25 ', '4.'].map(lapTimeMs)).toEqual([5000, 5500, 4250, 4000]);
    expect(['', '0', '-1', 'x', '1e3', '1,2,3', '99999999'].map(lapTimeMs)).toEqual(
      Array(7).fill(null),
    );
  });
});

describe('the choice', () => {
  it('is what the draft says', () => {
    const chosen = draft({
      from: '2020-01-01',
      drivers: ['ann'],
      without: ['r'],
      records: { ring: '4,5', oval: '5' },
    });
    expect(choiceOf(chosen, single, content)).toEqual({
      kinds: ['names', 'tracks', 'races', 'laps'],
      from: '2020-01-01',
      to: null,
      drivers: ['ann'],
      without: ['r'],
      again: [],
      names: {},
      tracks: {},
      // The oval keeps only its name, so it has no records.
      records: { ring: 4500 },
    });
  });

  it('has only kinds and days without a preview', () => {
    const chosen = { ...withFormat(newDraft(), blind), to: '2021-12-31', drivers: ['ann'] };
    expect(choiceOf(chosen, blind, null)).toEqual({
      kinds: ['names', 'tracks', 'races', 'laps'],
      from: null,
      to: '2021-12-31',
    });
  });

  it('has race series only with the races they are made of', () => {
    const kinds = (of: Draft['kinds']) => choiceOf(draft({ kinds: of }), single, content).kinds;
    expect(kinds(['races', 'series'])).toEqual(['races', 'series']);
    expect(kinds(['laps', 'series'])).toEqual(['laps']);
  });

  it('says what is wrong with it', () => {
    const problem = (change: Partial<Draft>) => choiceProblem(draft(change), content);
    expect(problem({})).toBeNull();
    expect(problem({ kinds: [] })).toBe('nothing');
    expect(problem({ from: '2021-01-01', to: '2020-01-01' })).toBe('period');
    expect(problem({ records: { ring: '' } })).toBe('lap_time');
    expect(problem({ records: { oval: '' } })).toBeNull();
  });
});

describe('a report', () => {
  it('lists its kinds in one order', () => {
    const report = { kinds: { names: { new: 2 }, races: { there: 3 } }, laps: 0 };
    expect(reportRows(report).map(({ kind }) => kind)).toEqual(['races', 'names']);
    expect(changesNothing(report)).toBe(false);
    expect(changesNothing({ kinds: { races: { there: 3 } } })).toBe(true);
    expect(changesNothing({ laps: 4 })).toBe(false);
  });
});

it('names a few of many files', () => {
  expect(fileNames([file('a'), file('b')])).toBe('a, b');
  expect(fileNames(['a', 'b', 'c', 'd', 'e'].map((name) => file(name)))).toBe('a, b, c … (+2)');
});
