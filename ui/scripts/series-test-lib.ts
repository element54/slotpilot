// The pure parts of the test of the package of a series (`series-test.ts`):
// its arguments, reading a package, the form in which two installations are
// compared, what a preview says, and the checks of a step. Tested with
// Vitest (`series-test-lib.test.ts`); nothing here starts a service.

import { inflateRawSync } from 'node:zlib';
import { fieldChanges } from './update-test-lib.ts';

// ---------------------------------------------------------------------------
// Arguments

export interface SeriesTestArgs {
  /** Keep the data folders and the packages. */
  keep: boolean;
}

export const usage = `Usage: pnpm series-test [--keep]

  --keep   keep the data folders of the installations and the packages

SLOTPILOT_SERVER_BINARY may name a service built already.`;

/** The arguments after `node series-test.ts`; throws with the usage on a
 * mistake. */
export function parseArgs(argv: readonly string[]): SeriesTestArgs {
  const unknown = argv.find((arg) => arg !== '--keep');
  if (unknown !== undefined) throw new Error(`Unknown argument ${unknown}.\n\n${usage}`);
  return { keep: argv.includes('--keep') };
}

// ---------------------------------------------------------------------------
// The checks of a step

/** What a step looked at, and what of it was not as it should be. */
export class Checks {
  readonly problems: string[] = [];
  /** What to say of the step beside whether it went well. */
  readonly notes: string[] = [];
  count = 0;

  ok(what: string, holds: boolean, detail = '') {
    this.count += 1;
    if (!holds) this.problems.push(detail === '' ? what : `${what}: ${detail}`);
  }

  /** Whether `got` is `wanted`, compared as JSON; else what differs. */
  equal(what: string, got: unknown, wanted: unknown) {
    const found = differences(wanted, got);
    this.ok(what, found.length === 0, few(found));
  }
}

const shown = (value: unknown) => {
  const text = JSON.stringify(value) ?? 'nothing';
  return text.length > 160 ? `${text.slice(0, 160)}…` : text;
};

/** The first of `items`, and how many more there are. */
export const few = (items: readonly string[], most = 6): string =>
  items.length > most
    ? `${items.slice(0, most).join('; ')}; and ${items.length - most} more`
    : items.join('; ');

const valueAt = (value: unknown, path: string): unknown =>
  path
    .split(/\.|\[|\]/)
    .filter((part) => part !== '')
    .reduce<unknown>((at, key) => (at as Record<string, unknown> | undefined)?.[key], value);

/** Where `got` is not `wanted`, with both values. The keys of the objects
 * must hold no dots or brackets. */
export function differences(wanted: unknown, got: unknown): string[] {
  const { lost, changed } = fieldChanges(wanted, got);
  const added = fieldChanges(got, wanted).lost;
  return [
    ...lost.map((path) => `${path} missing, wanted ${shown(valueAt(wanted, path))}`),
    ...changed.map(
      (path) =>
        `${path || 'it'} is ${shown(valueAt(got, path))} instead of ${shown(valueAt(wanted, path))}`,
    ),
    ...added.map((path) => `${path} is ${shown(valueAt(got, path))}, wanted nothing`),
  ];
}

// ---------------------------------------------------------------------------
// Reading a package

/** The files of the ZIP archive `bytes` by name; only what SlotPilot
 * writes: stored or deflated, without ZIP64. */
export function unzip(bytes: Buffer): Map<string, Buffer> {
  const end = bytes.lastIndexOf(Buffer.from('PK\x05\x06', 'latin1'));
  if (end < 0) throw new Error('Not a ZIP file.');
  const files = new Map<string, Buffer>();
  let at = bytes.readUInt32LE(end + 16);
  for (let left = bytes.readUInt16LE(end + 10); left > 0; left--) {
    const method = bytes.readUInt16LE(at + 10);
    const packed = bytes.readUInt32LE(at + 20);
    const nameLength = bytes.readUInt16LE(at + 28);
    const header = bytes.readUInt32LE(at + 42);
    const name = bytes.toString('utf8', at + 46, at + 46 + nameLength);
    const start = header + 30 + bytes.readUInt16LE(header + 26) + bytes.readUInt16LE(header + 28);
    const data = bytes.subarray(start, start + packed);
    files.set(name, method === 0 ? data : inflateRawSync(data));
    at += 46 + nameLength + bytes.readUInt16LE(at + 30) + bytes.readUInt16LE(at + 32);
  }
  return files;
}

interface PackageItem {
  uuid: string;
  further_uuids?: string[];
  content: Record<string, unknown>;
}

/** What the test reads of `package.json`. */
export interface PackageDocument {
  series: PackageItem;
  days: PackageItem[];
  drivers: PackageItem[];
  cars: PackageItem[];
  teams: PackageItem[];
  results: PackageItem[];
  tracks: { uuid: string; name: string; logo?: string }[];
  race_profiles: { uuid: string }[];
}

export interface Package {
  document: PackageDocument;
  files: Map<string, Buffer>;
}

export function readPackage(bytes: Buffer): Package {
  const files = unzip(bytes);
  const json = files.get('package.json');
  if (json === undefined) throw new Error('No package.json in the package.');
  return { document: JSON.parse(json.toString()) as PackageDocument, files };
}

/** The UUID in the package of the driver, car, team or day called `name`. */
export function uuidOf(
  { document }: Package,
  kind: 'drivers' | 'cars' | 'teams' | 'days',
  name: string,
): string {
  const found = document[kind].filter(({ content }) => nameOf(content) === name);
  if (found.length !== 1) throw new Error(`${found.length} ${kind} called ${name} in the package.`);
  return found[0].uuid;
}

const nameOf = (content: Record<string, unknown>): string =>
  'first_name' in content
    ? [content.first_name, content.last_name].filter(Boolean).join(' ')
    : String(content.name);

const itemLists = ['days', 'drivers', 'cars', 'teams', 'results'] as const;

/** One name for each item of any of `packages`: of all the UUIDs it has on
 * any side the first in the alphabet. */
function oneName(packages: readonly Package[]): Map<string, string> {
  const names = new Map<string, string>();
  const find = (uuid: string): string => {
    const next = names.get(uuid);
    return next === undefined || next === uuid ? uuid : find(next);
  };
  for (const { document } of packages) {
    for (const item of [document.series, ...itemLists.flatMap((list) => document[list])]) {
      for (const further of item.further_uuids ?? []) {
        const [first, second] = [find(item.uuid), find(further)].sort();
        names.set(second, first);
        names.set(first, first);
      }
    }
  }
  // Race profiles made apart with the same content are one, and keep their
  // UUIDs.
  const profiles = new Map<string, string>();
  for (const { document, files } of packages) {
    for (const { uuid } of document.race_profiles) {
      const file = files.get(`race-profiles/${uuid}.json`)?.toString() ?? uuid;
      const content = file.replaceAll(uuid, '');
      names.set(uuid, profiles.get(content) ?? uuid);
      if (!profiles.has(content)) profiles.set(content, uuid);
    }
  }
  return new Map([...names.keys()].map((uuid) => [uuid, find(uuid)]));
}

/** Two packages in the same form: what they say of each item, without what
 * may differ between installations that hold the same: which of its UUIDs an
 * item has as its own, the states it went through, the times of the changes
 * and when a package was written. The photos, melodies and logos are named
 * by their content or their track, so their names stand for them. */
export function sameForm(packages: readonly Package[]): Record<string, unknown>[] {
  const names = oneName(packages);
  const uuid = /[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}/g;
  const named = <T>(value: T): T =>
    JSON.parse(JSON.stringify(value).replace(uuid, (found) => names.get(found) ?? found)) as T;
  return packages.map(({ document, files }) => {
    const list = (items: PackageItem[]) =>
      Object.fromEntries(
        named(items.map(({ uuid, content }) => ({ uuid, content })))
          .sort((a, b) => a.uuid.localeCompare(b.uuid))
          .map(({ uuid, content }) => [uuid, content]),
      );
    const json = (folder: string) =>
      Object.fromEntries(
        [...files]
          .filter(([name]) => name.startsWith(folder) && name.endsWith('.json'))
          .map(([name, bytes]) => [
            named(name.slice(folder.length, -'.json'.length)),
            named(JSON.parse(bytes.toString()) as unknown),
          ]),
      );
    return {
      series: named(document.series.content),
      order_of_days: named(document.days.map(({ uuid }) => uuid)),
      ...Object.fromEntries(itemLists.map((name) => [name, list(document[name])])),
      tracks: Object.fromEntries(
        document.tracks.map(({ uuid, ...track }) => [uuid, { ...track, as_of: undefined }]),
      ),
      documents: json('results/'),
      race_profiles: json('race-profiles/'),
      files: Object.fromEntries(
        named([...files.keys()])
          .filter((name) => !name.endsWith('.json'))
          .sort()
          .map((name) => [name.replaceAll('.', '_'), true]),
      ),
    };
  });
}

// ---------------------------------------------------------------------------
// What a preview says

export type ItemKind =
  'series' | 'days' | 'results' | 'drivers' | 'cars' | 'teams' | 'race_profiles';

export interface PreviewItem {
  uuid: string;
  id: number | null;
  name: string;
  status: 'new' | 'updated' | 'conflict' | 'kept' | 'unchanged' | 'deleted';
  taken: boolean;
  required: boolean;
  reason?: string;
  conflict?: { preselected: 'here' | 'there'; side: 'here' | 'there' };
  differences?: { field: string; here: string | null; there: string | null }[];
  driven?: boolean;
}

export interface Tally {
  new: number;
  updated: number;
  unchanged: number;
  kept: number;
  left_out: number;
}

export interface Preview {
  state: string;
  counts: Partial<Record<ItemKind, Tally>>;
  series: PreviewItem;
  days: PreviewItem[];
  results: PreviewItem[];
  drivers: PreviewItem[];
  cars: PreviewItem[];
  teams: PreviewItem[];
  race_profiles: PreviewItem[];
  notes: { what: string; name?: string; count: number }[];
}

export const previewKinds: readonly ItemKind[] = [
  'series',
  'days',
  'results',
  'drivers',
  'cars',
  'teams',
  'race_profiles',
];

export const itemsOf = (preview: Preview, kind: ItemKind): PreviewItem[] =>
  kind === 'series' ? [preview.series] : preview[kind];

/** How many of `kind` have each status, those there are only. */
export function statuses(preview: Preview, kind: ItemKind): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const { status } of itemsOf(preview, kind)) counts[status] = (counts[status] ?? 0) + 1;
  return counts;
}

/** The items of any kind with `status`, as `drivers: Mia Lindqvist`,
 * sorted. */
export const withStatus = (preview: Preview, status: PreviewItem['status']): string[] =>
  previewKinds
    .flatMap((kind) =>
      itemsOf(preview, kind)
        .filter((item) => item.status === status)
        .map((item) => `${kind}: ${item.name || '(no name)'}`),
    )
    .sort();

/** What taking the package over would change here, sorted. */
export const changing = (preview: Preview): string[] =>
  previewKinds
    .flatMap((kind) =>
      itemsOf(preview, kind)
        .filter(({ taken, status }) => taken && status !== 'unchanged')
        .map((item) => `${kind}: ${item.name || '(no name)'} (${item.status})`),
    )
    .sort();

// ---------------------------------------------------------------------------
// The files a driver gets

/** A picture of one colour, a photo or a logo. */
export const picture = (color: string): Buffer =>
  Buffer.from(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 100"><rect width="80" height="100" fill="${color}"/><circle cx="40" cy="38" r="18" fill="#f1d3b3"/></svg>`,
  );

/** A sound of `ms` milliseconds: a tone of `hz` as a WAV file. */
export function tone(hz: number, ms = 200): Buffer {
  const rate = 8000;
  const samples = Math.round((rate * ms) / 1000);
  const wav = Buffer.alloc(44 + samples * 2);
  wav.write('RIFF', 0, 'latin1');
  wav.writeUInt32LE(36 + samples * 2, 4);
  wav.write('WAVEfmt ', 8, 'latin1');
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(rate, 24);
  wav.writeUInt32LE(rate * 2, 28);
  wav.writeUInt16LE(2, 32);
  wav.writeUInt16LE(16, 34);
  wav.write('data', 36, 'latin1');
  wav.writeUInt32LE(samples * 2, 40);
  for (let i = 0; i < samples; i++) {
    wav.writeInt16LE(Math.round(8000 * Math.sin((2 * Math.PI * hz * i) / rate)), 44 + i * 2);
  }
  return wav;
}
