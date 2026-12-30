// The pure parts of the update test (`update-test.ts`): its arguments, the
// inventory of what an installation holds as the HTTP API lists it, the
// comparison of two inventories, and the report. Tested with Vitest
// (`update-test-lib.test.ts`); nothing here starts a service.

import { isAbsolute, relative, resolve } from 'node:path';

// ---------------------------------------------------------------------------
// Arguments

export interface UpdateTestArgs {
  /** The folder for the data, the builds and the report, outside the
   * repository. */
  out: string;
  /** The tag of the version to update from; the last tag if missing. */
  previous: string | null;
  /** A real backup file to restore in the new version as well. */
  backup: string | null;
  /** The new version's service binary, built already; built if missing. */
  currentBinary: string | null;
  /** The previous version's service binary, built already (with
   * `previousSrc`); built if missing. */
  previousBinary: string | null;
  /** A worktree of the previous version made already, which the test
   * leaves in place; made in `<out>` and removed afterwards if missing. */
  previousSrc: string | null;
  /** Where the previous version is built; `<out>/target-previous` if
   * missing. Never the target folder of the new version. */
  previousTarget: string | null;
  /** Keep the worktree the test made for the previous version. */
  keep: boolean;
}

export const usage = `Usage: pnpm update-test <out-folder> [options]

  --previous <tag>         the version to update from (default: the last tag)
  --backup <file>          a real backup to restore in the new version as well
  --current-binary <file>  the new version's service, built already
  --previous-src <dir>     a worktree of the previous version, made already (left in place)
  --previous-binary <file> the previous version's service, built already
  --previous-target <dir>  where to build the previous version (default: <out>/target-previous)
  --keep                   keep the worktree the test made for the previous version`;

/** The arguments after `node update-test.ts`; throws with the usage on a
 * mistake. */
export function parseArgs(argv: readonly string[]): UpdateTestArgs {
  const args: UpdateTestArgs = {
    out: '',
    previous: null,
    backup: null,
    currentBinary: null,
    previousBinary: null,
    previousSrc: null,
    previousTarget: null,
    keep: false,
  };
  const valued = {
    '--previous': 'previous',
    '--backup': 'backup',
    '--current-binary': 'currentBinary',
    '--previous-binary': 'previousBinary',
    '--previous-src': 'previousSrc',
    '--previous-target': 'previousTarget',
  } as const;
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--keep') {
      args.keep = true;
    } else if (arg in valued) {
      const value = argv[i + 1];
      if (value === undefined || value.startsWith('--'))
        throw new Error(`${arg} needs a value.\n\n${usage}`);
      args[valued[arg as keyof typeof valued]] = value;
      i++;
    } else if (arg.startsWith('-')) {
      throw new Error(`Unknown option ${arg}.\n\n${usage}`);
    } else if (args.out === '') {
      args.out = arg;
    } else {
      throw new Error(`One output folder only, not also ${arg}.\n\n${usage}`);
    }
  }
  if (args.out === '') throw new Error(usage);
  return args;
}

/** Whether `path` lies in `folder` (or is it). */
export function isInside(folder: string, path: string): boolean {
  const rel = relative(resolve(folder), resolve(path));
  return rel === '' || !(rel.startsWith('..') || isAbsolute(rel));
}

// ---------------------------------------------------------------------------
// The inventory

/** The lists the inventory reads, by name: the path of `GET`. Each answers
 * a list of items, or an object with one list in it. */
export const inventoryLists = {
  users: '/api/users',
  tokens: '/api/tokens',
  drivers: '/api/drivers',
  cars: '/api/cars',
  teams: '/api/teams',
  tracks: '/api/tracks',
  races: '/api/races',
  results: '/api/results',
  series: '/api/series',
  evenings: '/api/evenings',
  evening_templates: '/api/evenings/templates',
  presets: '/api/presets',
  themes: '/api/themes',
  layouts: '/api/layouts',
  certificate_designs: '/api/certificate-designs',
  extensions: '/api/extensions',
  plugins: '/api/plugins',
} as const;

export type ListName = keyof typeof inventoryLists;

/** What an installation holds: for each list, the keys of its items, or
 * the error of reading it. */
export type Inventory = Record<string, string[] | { error: string }>;

/** The items of a list's answer: the list itself, or the one list in an
 * object (`{ "series": [...] }`); none for anything else. */
export function itemsOf(body: unknown): unknown[] {
  if (Array.isArray(body)) return body;
  if (body !== null && typeof body === 'object') {
    const lists = Object.values(body).filter(Array.isArray);
    if (lists.length === 1) return lists[0];
  }
  return [];
}

/** The key of an item: its `id`, else `slug`, else `name`, as text; the
 * item as JSON if it has none. */
export function keyOf(item: unknown): string {
  if (item !== null && typeof item === 'object') {
    const record = item as Record<string, unknown>;
    for (const field of ['id', 'slug', 'name']) {
      const value = record[field];
      if (typeof value === 'string' || typeof value === 'number') return String(value);
    }
  }
  return JSON.stringify(item);
}

/** The keys of a list's answer, sorted. */
export const keysOf = (body: unknown): string[] => itemsOf(body).map(keyOf).sort();

export interface ListComparison {
  list: string;
  before: number | null;
  after: number | null;
  /** Keys before that are gone after. */
  missing: string[];
  /** Keys after that were not there before. */
  added: string[];
  /** Why a side could not be read. */
  error: string | null;
}

/** Each list of `before` against `after`: what is gone, what is new, and
 * which side could not be read. Lists only `after` has are compared too
 * (all of them added). */
export function compareInventories(before: Inventory, after: Inventory): ListComparison[] {
  const names = [...new Set([...Object.keys(before), ...Object.keys(after)])];
  return names.map((list) => {
    const was = before[list];
    const now = after[list];
    const errors = [
      was !== undefined && !Array.isArray(was) ? `before: ${was.error}` : null,
      now !== undefined && !Array.isArray(now) ? `after: ${now.error}` : null,
      now === undefined ? 'after: not read' : null,
    ].filter((error) => error !== null);
    const wasKeys = Array.isArray(was) ? was : [];
    const nowKeys = Array.isArray(now) ? now : [];
    return {
      list,
      before: Array.isArray(was) ? was.length : null,
      after: Array.isArray(now) ? now.length : null,
      missing: Array.isArray(now) ? wasKeys.filter((key) => !nowKeys.includes(key)) : [],
      added: Array.isArray(was) ? nowKeys.filter((key) => !wasKeys.includes(key)) : [],
      error: errors.length > 0 ? errors.join('; ') : null,
    };
  });
}

/** Whether nothing of `before` is lost in `after`: every list read on
 * both sides, no key gone. New keys are fine. */
export const nothingLost = (comparisons: ListComparison[]): boolean =>
  comparisons.every((c) => c.error === null && c.missing.length === 0);

/** Whether `after` holds exactly what `before` held. */
export const sameInventory = (comparisons: ListComparison[]): boolean =>
  nothingLost(comparisons) && comparisons.every((c) => c.added.length === 0);

/** The items of each list by their key, to compare their fields. */
export type Contents = Record<string, Record<string, unknown>>;

/** The items of a list's answer by their keys. */
export const contentsOf = (body: unknown): Record<string, unknown> =>
  Object.fromEntries(itemsOf(body).map((item) => [keyOf(item), item]));

// ---------------------------------------------------------------------------
// Profiles whose format changed since an older version

/** The device kinds renamed since 0.2.0: their old names, which only older
 * versions write, and their names now. */
export const renamedKinds: Readonly<Record<string, string>> = {
  legacy_arduino_due: 'cockpitxp_arduino_due',
  legacy_usb_box: 'cockpitxp_usb_box',
};

/** A track profile for each renamed device kind, under its old name and
 * with its settings: a relay and a sensor for each of two lanes. */
export const oldKindTracks = [
  { kind: 'legacy_arduino_due', port: '/dev/ttyACM7' },
  { kind: 'legacy_usb_box', box_number: 2 },
].map((connection) => ({
  format: 'slotpilot.track',
  version: 2,
  name: `Track with ${connection.kind}`,
  grid: 'past_line',
  devices: [{ id: 'box', name: 'Box', main: true, connection }],
  lanes: ['#3b82f6', '#ef4444'].map((color, lane) => ({
    color,
    min_lap_s: 1.5,
    sensor: { device: 'box', input: lane + 1, active: 'low' },
    power: { device: 'box', output: lane + 1, on: 'high' },
  })),
}));

/** The rain of a race profile without tire wear, at random on a grid as
 * versions up to 0.3.0 had it. */
export const rainOnly = {
  warning_s: 20,
  random: { every_s: 240, chance: 30, shortest_s: 60, longest_s: 180 },
};

/** The average times this version reads `rainOnly` as. */
export const rainOnlyAverages = {
  average_dry_s: 800,
  average_rain_s: 120,
  shortest_rain_s: 60,
  shortest_dry_s: 60,
};

/** The value at `path` of `item`; undefined where it leads nowhere. */
const at = (item: unknown, ...path: (string | number)[]): unknown =>
  path.reduce<unknown>(
    (value, key) =>
      value !== null && typeof value === 'object'
        ? (value as Record<string | number, unknown>)[key]
        : undefined,
    item,
  );

/** What is wrong with the track profile `after` made from `made`, one of
 * `oldKindTracks`: its device must have the kind's name now and the other
 * settings as they were; null if so. */
export function oldKindProblem(made: (typeof oldKindTracks)[number], after: unknown) {
  const { connection } = made.devices[0];
  const wanted = { ...connection, kind: renamedKinds[connection.kind] };
  const found = at(after, 'profile', 'devices', 0, 'connection');
  const kept =
    found !== null &&
    typeof found === 'object' &&
    Object.entries(wanted).every(([key, value]) => at(found, key) === value);
  return kept ? null : `${connection.kind} arrived as ${JSON.stringify(found) ?? 'nothing'}`;
}

/** What is wrong with the race profile `after` made with `rainOnly`: it
 * must have that rain, now by average times, and still no tire wear; null
 * if nothing. */
export function rainOnlyProblem(after: unknown): string | null {
  const rain = at(after, 'profile', 'rain');
  const lost = [
    ...(at(rain, 'warning_s') === rainOnly.warning_s ? [] : ['warning_s']),
    ...Object.entries(rainOnlyAverages)
      .filter(([key, value]) => at(rain, 'random', key) !== value)
      .map(([key]) => `random.${key}`),
  ];
  if (lost.length > 0) return `rain lost ${lost.join(', ')}: ${JSON.stringify(rain) ?? 'none'}`;
  const tires = at(after, 'profile', 'tires');
  return tires == null ? null : `tires came on: ${JSON.stringify(tires)}`;
}

// ---------------------------------------------------------------------------
// The speech settings, which up to 0.3.0 had one choice of who speaks

/** The former choices of who speaks the announcements. */
export const formerOutputs = ['auto', 'server', 'browser', 'off'] as const;

export type FormerOutput = (typeof formerOutputs)[number];

/** The Piper voices chosen before the update, by language: the French one
 * is gone by the time of it. */
export const speechVoices = { de: 'de_DE-update-low', fr: 'fr_FR-update-low' } as const;

/** The former speech settings beside the choice of who speaks. */
export const formerSpeech = {
  voices: { de: speechVoices.de, en: 'espeak-ng', fr: speechVoices.fr },
  muted: ['penalty'],
  short: ['finished'],
  prepare: false,
  pronunciations: { de: { Chaos: 'Kaos' } },
};

/** An entry of the speech table without its id. */
interface TableEntry {
  on: boolean;
  language: string | null;
  kind: string;
  voice?: string | null;
}

/** The table that `formerSpeech` with the choice `output` stands for, and
 * whether announcements are spoken. */
export function speechTable(output: FormerOutput): { speak: boolean; entries: TableEntry[] } {
  const on = output !== 'browser';
  const service: TableEntry[] = [
    { on, language: 'de', kind: 'piper', voice: speechVoices.de },
    { on, language: 'en', kind: 'espeak-ng' },
    { on, language: 'fr', kind: 'piper', voice: speechVoices.fr },
    { on, language: null, kind: 'piper', voice: null },
    { on, language: null, kind: 'espeak-ng' },
  ];
  const browser: TableEntry = { on: true, language: null, kind: 'browser' };
  const entries = {
    auto: [...service, browser],
    server: service,
    browser: [browser, ...service],
    off: [...service, browser],
  }[output];
  return { speak: output !== 'off', entries };
}

/** What is wrong with the speech settings `after` made from `formerSpeech`
 * with the choice `output`; null if nothing. */
export function speechProblem(output: FormerOutput, after: unknown): string | null {
  const wanted = speechTable(output);
  const words = (entry: unknown) => {
    const voice = at(entry, 'voice');
    return [
      at(entry, 'kind'),
      at(entry, 'language') ?? 'all',
      ...(voice == null ? [] : [`(${String(voice)})`]),
      ...(at(entry, 'on') === true ? [] : ['off']),
    ].join(' ');
  };
  const table = (entries: unknown) =>
    Array.isArray(entries) && entries.length > 0 ? entries.map(words).join(', ') : 'none';
  const found = table(at(after, 'entries'));
  const seconds = at(after, 'fallback_after_s');
  const { voices: _voices, ...others } = formerSpeech;
  const { lost, changed } = fieldChanges(others, after);
  const problems = [
    ...(at(after, 'speak') === wanted.speak ? [] : [`speak ${String(at(after, 'speak'))}`]),
    ...(found === table(wanted.entries) ? [] : [`the table is ${found}`]),
    ...(seconds === 5 ? [] : [`the next entry speaks after ${String(seconds)} s`]),
    ...(lost.length + changed.length === 0
      ? []
      : [`not kept: ${[...lost, ...changed].join(', ')}`]),
  ];
  return problems.length === 0 ? null : `${output}: ${problems.join('; ')}`;
}

// ---------------------------------------------------------------------------
// Series and race evenings, which up to 0.3.0 stood beside each other

/** What the test reads of a series (`GET /api/series/{id}`). */
export interface SeriesRead {
  series: { id: number; name: string; rounds: RoundRead[] };
  table: {
    rows: { place: number; total: number; competitor: { id: number }; cells: unknown[] }[];
  };
}

interface RoundRead {
  id: number;
  name: string;
  race: number | null;
  qualifying: number | null;
  /** The evening the round is; none up to 0.3.0. */
  evening?: number | null;
}

/** What the test reads of a race evening. */
export interface EveningRead {
  id: number;
  name: string;
  finished_at: string | null;
  current: number | null;
  sections: { kind: string; race_profile: string; status: string }[];
}

export interface RaceDaysRead {
  series: SeriesRead[];
  evenings: EveningRead[];
  /** The names of the stored plans (evening templates). */
  plans: string[];
}

/** A series' table by the driver's or team's id: place, total and the cell
 * of each round by its id, as the order of the rounds may change. */
const tableOf = ({ series, table }: SeriesRead) =>
  Object.fromEntries(
    table.rows.map(({ competitor, place, total, cells }) => [
      competitor.id,
      { place, total, rounds: Object.fromEntries(series.rounds.map((r, i) => [r.id, cells[i]])) },
    ]),
  );

/** The evening of `before` whose race counts for `round`, going by the
 * rounds after the update, which know their evening. */
const eveningOf = (round: RoundRead, before: RaceDaysRead) =>
  before.evenings.find((evening) => evening.id === round.evening);

/** What is wrong with the series and race evenings `after` the update of
 * `before`: each table says the same, each round is one evening and called
 * as it (a round without a name takes its evening's own), and an evening
 * open stays where it was. */
export function raceDayProblems(before: RaceDaysRead, after: RaceDaysRead): string[] {
  const problems: string[] = [];
  for (const was of before.series) {
    const { id, name } = was.series;
    const now = after.series.find((detail) => detail.series.id === id);
    if (now === undefined) {
      problems.push(`the series ${name} is gone`);
      continue;
    }
    const { lost, changed } = fieldChanges(tableOf(was), tableOf(now));
    if (lost.length + changed.length > 0)
      problems.push(`the table of ${name} changed: ${[...lost, ...changed].join(', ')}`);
    for (const round of was.series.rounds) {
      const kept = now.series.rounds.find((other) => other.id === round.id);
      const evening = after.evenings.find((other) => other.id === kept?.evening);
      if (kept === undefined || evening === undefined) {
        problems.push(`round ${round.id} of ${name} is no race day`);
        continue;
      }
      if (kept.race !== round.race || kept.qualifying !== round.qualifying)
        problems.push(`round ${round.id} of ${name} counts another result`);
      const own = eveningOf(kept, before)?.name ?? '';
      const wanted = round.name || (before.plans.includes(own) ? '' : own);
      if (kept.name !== wanted || evening.name !== wanted)
        problems.push(
          `round ${round.id} of ${name} is called "${kept.name}" and its evening "${evening.name}" instead of "${wanted}"`,
        );
    }
  }
  for (const was of before.evenings.filter(({ finished_at }) => finished_at === null)) {
    const now = after.evenings.find(({ id }) => id === was.id);
    const at = (evening: EveningRead) =>
      JSON.stringify([
        evening.finished_at,
        evening.current,
        evening.sections.map(({ kind, race_profile, status }) => [kind, race_profile, status]),
      ]);
    if (now === undefined || at(now) !== at(was))
      problems.push(`the open evening ${was.name} is not where it was`);
  }
  return problems;
}

// ---------------------------------------------------------------------------
// The fields of the items

export interface FieldChanges {
  /** Fields (`list/key: path`) there before and gone after. */
  lost: string[];
  /** Fields there on both sides with other values. */
  changed: string[];
}

/** The fields of `before` that `after` lacks or holds otherwise, by their
 * paths (`profile.lanes[1].color`). Fields only `after` has are new, not
 * changes. */
export function fieldChanges(before: unknown, after: unknown, path = ''): FieldChanges {
  const found: FieldChanges = { lost: [], changed: [] };
  const isObject = (value: unknown): value is Record<string, unknown> =>
    value !== null && typeof value === 'object' && !Array.isArray(value);
  if (isObject(before) && isObject(after)) {
    for (const [field, value] of Object.entries(before)) {
      const at = path === '' ? field : `${path}.${field}`;
      if (!(field in after)) {
        found.lost.push(at);
      } else {
        const inner = fieldChanges(value, after[field], at);
        found.lost.push(...inner.lost);
        found.changed.push(...inner.changed);
      }
    }
  } else if (Array.isArray(before) && Array.isArray(after)) {
    before.forEach((value, i) => {
      const at = `${path}[${i}]`;
      if (i >= after.length) {
        found.lost.push(at);
      } else {
        const inner = fieldChanges(value, after[i], at);
        found.lost.push(...inner.lost);
        found.changed.push(...inner.changed);
      }
    });
  } else if (JSON.stringify(before) !== JSON.stringify(after)) {
    found.changed.push(path);
  }
  return found;
}

/** The field changes of every item there on both sides, named
 * `list/key: path`. */
export function contentChanges(before: Contents, after: Contents): FieldChanges {
  const found: FieldChanges = { lost: [], changed: [] };
  for (const [list, items] of Object.entries(before)) {
    for (const [key, item] of Object.entries(items)) {
      const now = after[list]?.[key];
      if (now === undefined) continue;
      const changes = fieldChanges(item, now);
      found.lost.push(...changes.lost.map((path) => `${list}/${key}: ${path}`));
      found.changed.push(...changes.changed.map((path) => `${list}/${key}: ${path}`));
    }
  }
  return found;
}

// ---------------------------------------------------------------------------
// The interrupted race

/** Each lane's laps from a snapshot's standings. */
export function lapsByLane(
  standings: readonly { lane: number; laps: number }[],
): Record<number, number> {
  return Object.fromEntries(standings.map((standing) => [standing.lane, standing.laps]));
}

/** The lanes whose laps after the recovery are fewer than before the
 * crash, with both counts: none if the recovery kept every lap. */
export function lapsLost(
  before: Record<number, number>,
  after: Record<number, number>,
): { lane: number; before: number; after: number }[] {
  return Object.entries(before)
    .map(([lane, laps]) => ({ lane: Number(lane), before: laps, after: after[Number(lane)] ?? 0 }))
    .filter((entry) => entry.after < entry.before);
}

/** The error a service that did not start logged last; everything it said
 * if there is none. */
export const lastError = (output: string): string =>
  output.split('\n').findLast((line) => line.includes(' ERROR ')) ?? output;

/** The names of the backups the service wrote before updating its
 * database (`slotpilot-before-update-<time>.zip`). */
export const updateBackups = (files: readonly string[]): string[] =>
  files.filter((file) => /^slotpilot-before-update-.*\.zip$/.test(file)).sort();

// ---------------------------------------------------------------------------
// The report

/** One step of the test: `ok` true or false, or `null` for a note that
 * neither passes nor fails (what an older version can no longer read). */
export interface Step {
  name: string;
  ok: boolean | null;
  detail: string;
}

export interface UpdateReport {
  previous: string;
  current: string;
  steps: Step[];
  /** The inventory before the update against the one after it. */
  update: ListComparison[];
  /** The inventory of the backup against the one after restoring it. */
  restore: ListComparison[];
}

/** Whether the test passed: every step that counts passed. */
export const passed = (report: UpdateReport): boolean =>
  report.steps.every((step) => step.ok !== false);

const cell = (text: string) => text.replaceAll('|', '\\|').replaceAll('\n', ' ');

function comparisonTable(comparisons: ListComparison[]): string[] {
  const lines = [
    '| List | Before | After | Missing | Added | Error |',
    '|---|---|---|---|---|---|',
  ];
  for (const c of comparisons) {
    lines.push(
      `| ${c.list} | ${c.before ?? '–'} | ${c.after ?? '–'} | ${cell(c.missing.join(', ') || '–')} | ${cell(c.added.join(', ') || '–')} | ${cell(c.error ?? '–')} |`,
    );
  }
  return lines;
}

/** The report as Markdown. */
export function reportMarkdown(report: UpdateReport): string {
  const mark = (ok: boolean | null) => (ok === null ? 'note' : ok ? 'ok' : 'FAILED');
  const lines = [
    `# Update test: ${report.previous} → ${report.current}`,
    '',
    `Result: **${passed(report) ? 'passed' : 'FAILED'}**`,
    '',
    '## Steps',
    '',
    '| Step | Result | Detail |',
    '|---|---|---|',
    ...report.steps.map(
      (step) => `| ${cell(step.name)} | ${mark(step.ok)} | ${cell(step.detail)} |`,
    ),
    '',
    '## Inventory before and after the update',
    '',
    ...comparisonTable(report.update),
    '',
    '## Inventory of the backup and after restoring it',
    '',
    ...comparisonTable(report.restore),
    '',
  ];
  return lines.join('\n');
}
