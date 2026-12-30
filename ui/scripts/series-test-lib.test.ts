/// <reference types="node" />
import { deflateRawSync } from 'node:zlib';
import { describe, expect, it } from 'vitest';
import {
  changing,
  Checks,
  differences,
  few,
  parseArgs,
  readPackage,
  sameForm,
  statuses,
  tone,
  unzip,
  uuidOf,
  withStatus,
  type Preview,
  type PreviewItem,
} from './series-test-lib.ts';

/** A ZIP archive of `files`, the second and every other one deflated. */
function zip(files: Record<string, string>): Buffer {
  const parts: Buffer[] = [];
  const directory: Buffer[] = [];
  let at = 0;
  for (const [i, [name, text]] of Object.entries(files).entries()) {
    const deflated = i % 2 === 1;
    const data = deflated ? deflateRawSync(Buffer.from(text)) : Buffer.from(text);
    const local = Buffer.alloc(30);
    local.write('PK\x03\x04', 0, 'latin1');
    local.writeUInt16LE(name.length, 26);
    const central = Buffer.alloc(46);
    central.write('PK\x01\x02', 0, 'latin1');
    central.writeUInt16LE(deflated ? 8 : 0, 10);
    central.writeUInt32LE(data.length, 20);
    central.writeUInt16LE(name.length, 28);
    central.writeUInt32LE(at, 42);
    parts.push(local, Buffer.from(name), data);
    directory.push(central, Buffer.from(name));
    at += 30 + name.length + data.length;
  }
  const end = Buffer.alloc(22);
  end.write('PK\x05\x06', 0, 'latin1');
  end.writeUInt16LE(Object.keys(files).length, 10);
  end.writeUInt32LE(at, 16);
  return Buffer.concat([...parts, ...directory, end]);
}

const id = (n: number) => `00000000-0000-4000-8000-${String(n).padStart(12, '0')}`;

/** A package with one driver, a day they are entered for and its result. */
function packageWith(driver: number, further: number[], changes: Record<string, unknown> = {}) {
  const item = (uuid: string, content: unknown) => ({
    uuid,
    versions: [id(900 + driver)],
    changed_at: `2026-12-30T10:00:0${driver}Z`,
    content,
  });
  const profile = id(70 + driver);
  return readPackage(
    zip({
      'package.json': JSON.stringify({
        created_at: `2026-12-30T11:00:0${driver}Z`,
        series: item(id(50), { name: 'Cup' }),
        days: [
          item(id(51), {
            name: 'Day',
            entrants: [{ driver: id(driver) }],
            plan: [{ kind: 'race', race_profile: profile }],
          }),
        ],
        drivers: [
          {
            ...item(id(driver), { first_name: 'Mia', last_name: 'Berg', ...changes }),
            further_uuids: further.map(id),
          },
        ],
        cars: [],
        teams: [],
        results: [item(id(60), { run: 'abc', drivers: [id(driver)] })],
        tracks: [{ uuid: id(80), name: 'Club', as_of: `2026-12-30T10:00:0${driver}Z` }],
        race_profiles: [{ uuid: profile }],
      }),
      [`results/${id(60)}.json`]: JSON.stringify({ kind: 'race' }),
      [`race-profiles/${profile}.json`]: JSON.stringify({ name: 'Sprint', uuid: profile }),
      'photos/ab12.svg': '<svg/>',
    }),
  );
}

describe('the arguments', () => {
  it('are none but --keep', () => {
    expect(parseArgs([])).toEqual({ keep: false });
    expect(parseArgs(['--keep'])).toEqual({ keep: true });
    expect(() => parseArgs(['out'])).toThrow('Usage: pnpm series-test');
  });
});

describe('the checks of a step', () => {
  it('keep what was not as it should be', () => {
    const see = new Checks();
    see.equal('same', { a: [1, null] }, { a: [1, null] });
    see.equal('other', { a: [1, 2] }, { a: [1, 3] });
    see.ok('held', true);
    see.ok('not held', false);
    expect(see.count).toBe(4);
    expect(see.problems).toEqual(['other: a[1] is 2 instead of 3', 'not held']);
  });

  it('see what is missing, other and too much', () => {
    expect(differences({ a: 1, b: { c: 'x' } }, { b: { c: 'y' }, d: [] })).toEqual([
      'a missing, wanted 1',
      'b.c is "y" instead of "x"',
      'd is [], wanted nothing',
    ]);
    expect(differences([1], [1, 2])).toEqual(['[1] is 2, wanted nothing']);
    expect(differences(null, null)).toEqual([]);
  });

  it('name the first few only', () => {
    expect(few(['a', 'b'], 2)).toBe('a; b');
    expect(few(['a', 'b', 'c'], 2)).toBe('a; b; and 1 more');
  });
});

describe('a package', () => {
  it('is read from a ZIP file, stored or deflated', () => {
    const files = unzip(zip({ 'a.txt': 'stored', 'b/c.txt': 'deflated'.repeat(20) }));
    expect([...files].map(([name, bytes]) => [name, bytes.toString()])).toEqual([
      ['a.txt', 'stored'],
      ['b/c.txt', 'deflated'.repeat(20)],
    ]);
    expect(() => unzip(Buffer.from('no archive'))).toThrow('Not a ZIP file');
  });

  it('names who is in it', () => {
    expect(uuidOf(packageWith(1, []), 'drivers', 'Mia Berg')).toBe(id(1));
    expect(uuidOf(packageWith(1, []), 'days', 'Day')).toBe(id(51));
    expect(() => uuidOf(packageWith(1, []), 'drivers', 'Tom')).toThrow('0 drivers called Tom');
  });

  it('is the same from two installations that call a driver by other UUIDs', () => {
    const [a, b] = sameForm([packageWith(1, [2]), packageWith(2, [1])]);
    expect(differences(a, b)).toEqual([]);
  });

  it('is another when they do not know that it is the same driver', () => {
    const [a, b] = sameForm([packageWith(1, []), packageWith(2, [])]);
    expect(differences(a, b)).not.toEqual([]);
  });

  it('is another when a driver differs', () => {
    const [a, b] = sameForm([packageWith(1, [2]), packageWith(2, [1], { last_name: 'Burg' })]);
    expect(differences(a, b)).toEqual([`drivers.${id(1)}.last_name is "Burg" instead of "Berg"`]);
  });
});

describe('a preview', () => {
  const item = (name: string, status: PreviewItem['status'], taken = true): PreviewItem => ({
    uuid: id(1),
    id: null,
    name,
    status,
    taken,
    required: false,
  });
  const preview: Preview = {
    state: 'x',
    counts: {},
    series: item('Cup', 'unchanged'),
    days: [item('', 'new'), item('Final', 'updated')],
    results: [],
    drivers: [item('Mia', 'conflict', false), item('Ben', 'deleted', false)],
    cars: [],
    teams: [],
    race_profiles: [],
    notes: [],
  };

  it('is counted and named by status', () => {
    expect(statuses(preview, 'days')).toEqual({ new: 1, updated: 1 });
    expect(statuses(preview, 'series')).toEqual({ unchanged: 1 });
    expect(withStatus(preview, 'conflict')).toEqual(['drivers: Mia']);
  });

  it('says what would change here', () => {
    expect(changing(preview)).toEqual(['days: (no name) (new)', 'days: Final (updated)']);
  });
});

it('a tone is a WAV file as long as it says', () => {
  const wav = tone(440, 100);
  expect(wav.toString('latin1', 0, 4)).toBe('RIFF');
  expect(wav.readUInt32LE(4)).toBe(wav.length - 8);
  expect(wav.readUInt32LE(40)).toBe(wav.length - 44);
});
