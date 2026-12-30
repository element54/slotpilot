/// <reference types="node" />
import { describe, expect, it } from 'vitest';
import {
  compareInventories,
  contentChanges,
  contentsOf,
  fieldChanges,
  formerOutputs,
  formerSpeech,
  isInside,
  itemsOf,
  keyOf,
  keysOf,
  lastError,
  lapsByLane,
  lapsLost,
  nothingLost,
  oldKindProblem,
  oldKindTracks,
  parseArgs,
  passed,
  raceDayProblems,
  rainOnly,
  rainOnlyAverages,
  rainOnlyProblem,
  reportMarkdown,
  sameInventory,
  speechProblem,
  speechTable,
  updateBackups,
  type RaceDaysRead,
  type UpdateReport,
} from './update-test-lib.ts';

it('takes the error out of what a service says that does not start', () => {
  const said = 'exit code 1:\nT  WARN a: no UI\n\nT ERROR a: cannot open b\n';
  expect(lastError(said)).toBe('T ERROR a: cannot open b');
  expect(lastError('killed')).toBe('killed');
});

describe('the series and race evenings after an update', () => {
  const cell = (points: number | null) => ({ points, dropped: false });
  const evening = (id: number, name: string, more: object = {}) => ({
    id,
    name,
    finished_at: '2026-12-20T20:00:00Z',
    current: null,
    sections: [{ kind: 'race', race_profile: 'heats', status: 'done' }],
    ...more,
  });
  const open = evening(3, 'Tonight', {
    finished_at: null,
    current: 1,
    sections: [
      { kind: 'practice', race_profile: 'laps', status: 'done' },
      { kind: 'race', race_profile: 'heats', status: 'pending' },
    ],
  });
  const round = (id: number, name: string, race: number | null, more: object = {}) => ({
    id,
    name,
    race,
    qualifying: null,
    ...more,
  });
  const before: RaceDaysRead = {
    series: [
      {
        series: {
          id: 1,
          name: 'Cup',
          rounds: [round(1, '', 11), round(2, 'Finale', null), round(3, '', 12)],
        },
        table: {
          rows: [
            {
              place: 1,
              total: 18,
              competitor: { id: 7 },
              cells: [cell(10), cell(null), cell(8)],
            },
          ],
        },
      },
    ],
    evenings: [evening(1, 'Autumn night'), evening(2, 'Club night'), open],
    plans: ['Club night'],
  };
  /** Brought up to date: the rounds in another order, each with its
   * evening, the second one with a new one. */
  const after = (): RaceDaysRead => ({
    series: [
      {
        series: {
          id: 1,
          name: 'Cup',
          rounds: [
            round(1, 'Autumn night', 11, { evening: 1 }),
            round(3, '', 12, { evening: 2 }),
            round(2, 'Finale', null, { evening: 4 }),
          ],
        },
        table: {
          rows: [
            {
              place: 1,
              total: 18,
              competitor: { id: 7 },
              cells: [cell(10), cell(8), cell(null)],
            },
          ],
        },
      },
    ],
    evenings: [
      evening(1, 'Autumn night'),
      evening(2, ''),
      open,
      evening(4, 'Finale', { finished_at: null }),
    ],
    plans: ['Club night'],
  });

  it('are fine with the same tables, and rounds called as their evenings', () => {
    expect(raceDayProblems(before, after())).toEqual([]);
    expect(raceDayProblems(after(), after())).toEqual([]);
  });

  it('are not with another table, name or result, or without an evening', () => {
    const points = after();
    points.series[0].table.rows[0].total = 10;
    expect(raceDayProblems(before, points)).toEqual(['the table of Cup changed: 7.total']);
    const name = after();
    name.evenings[1] = evening(2, 'Club night');
    expect(raceDayProblems(before, name)[0]).toContain('its evening "Club night" instead of ""');
    const alone = after();
    alone.series[0].series.rounds[2].evening = null;
    expect(raceDayProblems(before, alone)).toEqual(['round 2 of Cup is no race day']);
    const other = after();
    other.series[0].series.rounds[1].race = 13;
    expect(raceDayProblems(before, other)).toEqual(['round 3 of Cup counts another result']);
    expect(raceDayProblems(before, { ...after(), series: [] })).toEqual(['the series Cup is gone']);
  });

  it('are not with the open evening elsewhere', () => {
    const moved = after();
    moved.evenings[2] = { ...open, current: 0 };
    expect(raceDayProblems(before, moved)).toEqual([
      'the open evening Tonight is not where it was',
    ]);
  });
});

describe('the arguments of the update test', () => {
  it('take the output folder and the options', () => {
    expect(
      parseArgs([
        '/tmp/out',
        '--previous',
        'v0.2.0',
        '--backup',
        '/b.zip',
        '--current-binary',
        '/bin/s',
        '--previous-target',
        '/t',
        '--previous-src',
        '/w',
        '--previous-binary',
        '/bin/p',
        '--keep',
      ]),
    ).toEqual({
      out: '/tmp/out',
      previous: 'v0.2.0',
      backup: '/b.zip',
      currentBinary: '/bin/s',
      previousBinary: '/bin/p',
      previousSrc: '/w',
      previousTarget: '/t',
      keep: true,
    });
  });

  it('default to the last tag, no backup and building both', () => {
    expect(parseArgs(['out'])).toEqual({
      out: 'out',
      previous: null,
      backup: null,
      currentBinary: null,
      previousBinary: null,
      previousSrc: null,
      previousTarget: null,
      keep: false,
    });
  });

  it('refuse a missing folder, a missing value, an unknown option and a second folder', () => {
    expect(() => parseArgs([])).toThrow(/Usage/);
    expect(() => parseArgs(['out', '--previous'])).toThrow(/needs a value/);
    expect(() => parseArgs(['out', '--previous', '--keep'])).toThrow(/needs a value/);
    expect(() => parseArgs(['out', '--fast'])).toThrow(/Unknown option/);
    expect(() => parseArgs(['out', 'other'])).toThrow(/One output folder/);
  });
});

describe('isInside', () => {
  it('tells a folder in the repository from one outside', () => {
    expect(isInside('/repo', '/repo')).toBe(true);
    expect(isInside('/repo', '/repo/ui/x')).toBe(true);
    expect(isInside('/repo', '/repository')).toBe(false);
    expect(isInside('/repo', '/tmp/out')).toBe(false);
  });
});

describe('the inventory', () => {
  it('takes the items of a list or of the one list in an object', () => {
    expect(itemsOf([1, 2])).toEqual([1, 2]);
    expect(itemsOf({ series: [1], total: 1 })).toEqual([1]);
    expect(itemsOf({ a: [1], b: [2] })).toEqual([]);
    expect(itemsOf(null)).toEqual([]);
  });

  it('keys an item by its id, slug or name', () => {
    expect(keyOf({ id: 4, name: 'x' })).toBe('4');
    expect(keyOf({ slug: 'tv-1', name: 'x' })).toBe('tv-1');
    expect(keyOf({ name: 'admin' })).toBe('admin');
    expect(keyOf({ other: true })).toBe('{"other":true}');
    expect(keysOf([{ id: 'b' }, { id: 'a' }])).toEqual(['a', 'b']);
  });

  it('finds what is gone, what is new and what could not be read', () => {
    const comparisons = compareInventories(
      { drivers: ['1', '2'], cars: ['1'], teams: { error: '500' }, tracks: ['club'] },
      { drivers: ['1', '3'], cars: ['1'], teams: ['1'], themes: ['neon'] },
    );
    expect(comparisons).toEqual([
      { list: 'drivers', before: 2, after: 2, missing: ['2'], added: ['3'], error: null },
      { list: 'cars', before: 1, after: 1, missing: [], added: [], error: null },
      { list: 'teams', before: null, after: 1, missing: [], added: [], error: 'before: 500' },
      { list: 'tracks', before: 1, after: null, missing: [], added: [], error: 'after: not read' },
      { list: 'themes', before: null, after: 1, missing: [], added: [], error: null },
    ]);
    expect(nothingLost(comparisons)).toBe(false);
  });

  it('counts new items as nothing lost, but not as the same', () => {
    const comparisons = compareInventories({ drivers: ['1'] }, { drivers: ['1', '2'] });
    expect(nothingLost(comparisons)).toBe(true);
    expect(sameInventory(comparisons)).toBe(false);
    expect(sameInventory(compareInventories({ drivers: ['1'] }, { drivers: ['1'] }))).toBe(true);
  });
});

describe('the speech settings of the former form', () => {
  /** The settings this version should give for `output`. */
  const arrived = (output: (typeof formerOutputs)[number]) => {
    const { speak, entries } = speechTable(output);
    const { muted, short, prepare, pronunciations } = formerSpeech;
    return {
      speak,
      entries: entries.map((entry, i) => ({ id: `entry-${i}`, ...entry })),
      fallback_after_s: 5,
      ...{ muted, short, prepare, pronunciations },
      engines: { piper: true, espeak: true },
      paused: [],
    };
  };
  const languagesOn = (output: (typeof formerOutputs)[number]) =>
    speechTable(output)
      .entries.filter((entry) => entry.on)
      .map((entry) => `${entry.kind} ${entry.language ?? 'all'}`);

  it('stand for the voices chosen, then each kind for every language', () => {
    const service = ['piper de', 'espeak-ng en', 'piper fr', 'piper all', 'espeak-ng all'];
    expect(languagesOn('auto')).toEqual([...service, 'browser all']);
    expect(languagesOn('server')).toEqual(service);
    expect(languagesOn('browser')).toEqual(['browser all']);
    expect(speechTable('browser').entries).toHaveLength(6);
    expect(speechTable('off')).toEqual({ ...speechTable('auto'), speak: false });
  });

  it('have no problem when they arrive as that table', () => {
    for (const output of formerOutputs) {
      expect(speechProblem(output, arrived(output))).toBeNull();
    }
  });

  it('have one if the switch, an entry, their order or another setting differs', () => {
    const auto = arrived('auto');
    expect(speechProblem('auto', { ...auto, speak: false })).toMatch(/^auto: speak false/);
    expect(speechProblem('auto', { ...auto, entries: auto.entries.slice(1) })).toMatch(
      /^auto: the table is espeak-ng en, /,
    );
    expect(speechProblem('auto', { ...auto, entries: auto.entries.toReversed() })).toMatch(
      /the table is browser all, /,
    );
    const otherVoice = auto.entries.map((entry) =>
      entry.kind === 'piper' && entry.language === 'fr' ? { ...entry, voice: null } : entry,
    );
    expect(speechProblem('auto', { ...auto, entries: otherVoice })).toMatch(/the table is/);
    expect(speechProblem('auto', { ...auto, fallback_after_s: 15 })).toMatch(/after 15 s/);
    expect(speechProblem('auto', { ...auto, muted: [] })).toMatch(/not kept: muted/);
    expect(speechProblem('off', { ...formerSpeech, output: 'off' })).toMatch(/the table is none/);
  });
});

describe('the fields of the items', () => {
  it('finds fields lost and changed, not those added', () => {
    expect(
      fieldChanges(
        { name: 'Club', lanes: [{ color: 'red' }, { color: 'blue' }], fuel: { on: true } },
        { name: 'Club', lanes: [{ color: 'red', min: 1 }], version: 3, fuel: { on: false } },
      ),
    ).toEqual({ lost: ['lanes[1]'], changed: ['fuel.on'] });
    expect(fieldChanges({ a: null }, { a: 0 })).toEqual({ lost: [], changed: ['a'] });
    expect(fieldChanges({ a: { b: 1 } }, {})).toEqual({ lost: ['a'], changed: [] });
  });

  it('compares the items there on both sides by their keys', () => {
    const before = { tracks: contentsOf([{ id: 'club', name: 'Club', grid: 'past_line' }]) };
    const after = {
      tracks: contentsOf([
        { id: 'club', name: 'Club track' },
        { id: 'new', name: 'New' },
      ]),
    };
    expect(contentChanges(before, after)).toEqual({
      lost: ['tracks/club: grid'],
      changed: ['tracks/club: name'],
    });
    expect(contentChanges(before, {})).toEqual({ lost: [], changed: [] });
  });
});

describe('the interrupted race', () => {
  it('finds the lanes that lost laps in the recovery', () => {
    const before = lapsByLane([
      { lane: 0, laps: 6 },
      { lane: 1, laps: 5 },
    ]);
    expect(lapsLost(before, { 0: 6, 1: 6 })).toEqual([]);
    expect(lapsLost(before, { 0: 5 })).toEqual([
      { lane: 0, before: 6, after: 5 },
      { lane: 1, before: 5, after: 0 },
    ]);
  });

  it('knows the backups made before an update by their names', () => {
    expect(
      updateBackups([
        'slotpilot-auto-20261222T100000Z.zip',
        'slotpilot-before-update-20261222T100001Z-2.zip',
        'slotpilot-before-update-20261222T100001Z.zip',
        '.slotpilot-before-update-x.tmp',
      ]),
    ).toEqual([
      'slotpilot-before-update-20261222T100001Z-2.zip',
      'slotpilot-before-update-20261222T100001Z.zip',
    ]);
  });
});

describe('the report', () => {
  const report: UpdateReport = {
    previous: 'v0.2.0',
    current: '4d9baa0a',
    steps: [
      { name: 'starts', ok: true, detail: 'answered in 2 s' },
      { name: 'way back', ok: null, detail: 'v0.2.0 refuses the database | too new' },
    ],
    update: compareInventories({ drivers: ['1'] }, { drivers: ['1'] }),
    restore: compareInventories({ drivers: ['1'] }, { drivers: [] }),
  };

  it('passes when no step failed; notes do not count', () => {
    expect(passed(report)).toBe(true);
    expect(
      passed({ ...report, steps: [...report.steps, { name: 'x', ok: false, detail: '' }] }),
    ).toBe(false);
  });

  it('is a Markdown page with the steps and both comparisons', () => {
    const page = reportMarkdown(report);
    expect(page).toContain('# Update test: v0.2.0 → 4d9baa0a');
    expect(page).toContain('Result: **passed**');
    expect(page).toContain('| way back | note | v0.2.0 refuses the database \\| too new |');
    expect(page).toContain('| drivers | 1 | 0 | 1 | – | – |');
  });
});

describe('the profiles in an older format', () => {
  const [due, box] = oldKindTracks;
  const arrived = (connection: object) => ({ id: 'x', profile: { devices: [{ connection }] } });

  it('arrive with the device kinds named as now and their settings kept', () => {
    expect(
      oldKindProblem(due, arrived({ kind: 'cockpitxp_arduino_due', port: '/dev/ttyACM7' })),
    ).toBeNull();
    expect(oldKindProblem(box, arrived({ kind: 'cockpitxp_usb_box', box_number: 2 }))).toBeNull();
    expect(oldKindProblem(box, arrived({ kind: 'cockpitxp_usb_box' }))).toMatch(/legacy_usb_box/);
    expect(oldKindProblem(box, arrived({ kind: 'legacy_usb_box', box_number: 2 }))).not.toBeNull();
    expect(oldKindProblem(due, undefined)).toMatch(/nothing/);
  });

  it('arrive with rain and still no tire wear', () => {
    const race = (rain: unknown, tires?: unknown) => ({ profile: { rain, tires } });
    // The change of tires has moved to the rain since, and rain at random
    // comes by average times.
    const updated = { ...rainOnly, random: rainOnlyAverages };
    expect(rainOnlyProblem(race({ ...updated, change_s: 5 }))).toBeNull();
    expect(rainOnlyProblem(race(updated, null))).toBeNull();
    expect(rainOnlyProblem(race(updated, { wear_per_lap: 2 }))).toMatch(/tires/);
    expect(rainOnlyProblem(race({ ...updated, random: null }))).toMatch(/random.average_dry_s/);
    expect(rainOnlyProblem(race(rainOnly))).toMatch(/random.average_rain_s/);
    expect(rainOnlyProblem(undefined)).toMatch(/none/);
  });
});
