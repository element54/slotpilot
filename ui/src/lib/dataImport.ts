// The data import of another race program (DataImportPage.svelte), what
// needs neither the service nor the page: the steps, which files to send,
// and how the choice is made of what is ticked. Nothing here knows a
// format; everything about one comes from the service.

import type {
  DataImportChoice,
  DataImportKind,
  DataImportReport,
  DataImportTally,
  NameTarget,
  SourceContent,
  SourceFormat,
  SourceName,
  SourceRace,
  SourceTrack,
  TrackTarget,
} from './api';
import { limits } from './limits';

// ---------------------------------------------------------------------------
// The draft

export const importSteps = ['format', 'source', 'choice', 'names', 'summary'] as const;
export type ImportStep = (typeof importSteps)[number];

/** What is chosen so far. It is kept over a reload of the page, so it holds
 * no files and nothing the service can tell again. */
export interface Draft {
  step: ImportStep;
  format: string | null;
  /** The upload the service has, by its id. */
  upload: string | null;
  /** What was sent, to show it: a folder, an archive or file names. */
  sent: string;
  /** Another format the source fits as well, for a second import. */
  also: string | null;
  kinds: DataImportKind[];
  /** The first and the last day (`YYYY-MM-DD`), `''` for none. */
  from: string;
  to: string;
  /** Only races and laps of these names; empty: of all. */
  drivers: string[];
  /** Races not to take. */
  without: string[];
  /** Races deleted here that are to come back. */
  again: string[];
  /** What names and tracks become, where it is not as proposed. */
  names: Record<string, NameTarget>;
  tracks: Record<string, TrackTarget>;
  /** Tracks whose laps count for the records, with the shortest credible
   * lap time in seconds as typed. */
  records: Record<string, string>;
  /** While an import runs: the imports there were before, so a page
   * loaded again can tell whether it was made. */
  before: number[] | null;
}

export function newDraft(): Draft {
  return {
    step: 'format',
    format: null,
    upload: null,
    sent: '',
    also: null,
    kinds: [],
    from: '',
    to: '',
    drivers: [],
    without: [],
    again: [],
    names: {},
    tracks: {},
    records: {},
    before: null,
  };
}

/** The draft as `JSON.stringify` stored it; a new one for anything that
 * does not look like one. */
export function parseDraft(stored: string | null): Draft {
  const fresh = newDraft();
  try {
    const value: unknown = JSON.parse(stored ?? '');
    if (typeof value !== 'object' || value === null) return fresh;
    const kind = (what: unknown) => (Array.isArray(what) ? 'array' : typeof what);
    for (const [key, own] of Object.entries(fresh)) {
      const kept = (value as Record<string, unknown>)[key];
      const nullable = ['format', 'upload', 'also', 'before'].includes(key);
      const wanted = key === 'before' ? 'array' : nullable ? 'string' : kind(own);
      if (kept === null ? !nullable : kind(kept) !== wanted) return fresh;
    }
    const draft = value as Draft;
    return importSteps.includes(draft.step) ? draft : fresh;
  } catch {
    return fresh;
  }
}

/** The steps of an import from `format`: without a preview nobody knows
 * the names in it, so there is nothing to map. */
export function stepsOf(format: SourceFormat | null): readonly ImportStep[] {
  return format !== null && !format.preview
    ? importSteps.filter((step) => step !== 'names')
    : importSteps;
}

/** The kinds chosen in the preview; race series are asked for with the
 * mapping, as they are off unless wanted. */
export const kindsOffered = (format: SourceFormat): DataImportKind[] =>
  format.preview ? format.delivers.filter((kind) => kind !== 'series') : format.delivers;

/** `draft` from `format`: all of its kinds but race series. What was
 * chosen before stays, as names, tracks and races are recognised in every
 * format of a program. */
export function withFormat(draft: Draft, format: SourceFormat): Draft {
  if (draft.format === format.id) return draft;
  return {
    ...draft,
    format: format.id,
    upload: null,
    sent: '',
    also: null,
    kinds: format.delivers.filter((kind) => kind !== 'series'),
  };
}

/** `draft` without what `content` does not have, which the service would
 * refuse: after other files were sent. */
export function fittingDraft(draft: Draft, content: SourceContent): Draft {
  const names = new Set(content.names.map((name) => name.key));
  const tracks = new Set(content.tracks.map((track) => track.key));
  const only = <T>(of: Record<string, T>, known: Set<string>) =>
    Object.fromEntries(Object.entries(of).filter(([key]) => known.has(key)));
  const named = Object.entries(only(draft.names, names)).filter(
    ([, target]) => target.as !== 'same_as' || names.has(target.name),
  );
  return {
    ...draft,
    drivers: draft.drivers.filter((key) => names.has(key)),
    names: Object.fromEntries(named),
    tracks: only(draft.tracks, tracks),
    records: only(draft.records, tracks),
  };
}

// ---------------------------------------------------------------------------
// Files

/** Files a database may leave beside its own while it is in use: sent
 * along, so the service can tell. */
const JOURNALS = ['-journal', '-wal'];

/** A file picked, with the folder it lies in as far as the browser says. */
interface Picked {
  file: File;
  folder: string;
  name: string;
}

function picked(file: File): Picked {
  const path = file.webkitRelativePath || file.name;
  const cut = path.lastIndexOf('/');
  return { file, folder: path.slice(0, Math.max(cut, 0)), name: path.slice(cut + 1) };
}

/** Files of a format that lie in one folder. */
export interface SourceFolder {
  /** With the folders above it; `''` for files picked one by one. */
  folder: string;
  files: File[];
  bytes: number;
}

/** The files of `files` that `format` reads, by folder, those with most
 * of them first: a source has to come from one folder. */
export function sourceFolders(format: SourceFormat, files: readonly File[]): SourceFolder[] {
  const main = format.files.map((file) => file.name.toLowerCase());
  const beside = format.files.flatMap((file) => (file.with ? [file.with.toLowerCase()] : []));
  const folders = new Map<string, SourceFolder & { fits: boolean }>();
  for (const { file, folder, name } of files.map(picked)) {
    const lower = name.toLowerCase();
    const journal = JOURNALS.find((end) => lower.endsWith(end));
    const own = journal ? lower.slice(0, -journal.length) : lower;
    const isMain = main.includes(own);
    if (!isMain && !beside.includes(own)) continue;
    const found = folders.get(folder) ?? { folder, files: [], bytes: 0, fits: false };
    found.files.push(file);
    found.bytes += file.size;
    found.fits ||= isMain && journal === undefined;
    folders.set(folder, found);
  }
  return [...folders.values()]
    .filter((found) => found.fits)
    .map(({ folder, files, bytes }) => ({ folder, files, bytes }))
    .sort((a, b) => b.files.length - a.files.length || a.folder.localeCompare(b.folder));
}

/** The ZIP archive picked, if it is just one. */
export function archiveOf(files: readonly File[]): File | null {
  return files.length === 1 && files[0].name.toLowerCase().endsWith('.zip') ? files[0] : null;
}

/** The formats `files` have something of. */
export const formatsOf = (formats: readonly SourceFormat[], files: readonly File[]) =>
  formats.filter((format) => sourceFolders(format, files).length > 0);

/** Whether the service would refuse `files` for their size. */
export function tooLarge(files: readonly File[]): boolean {
  const archive = archiveOf(files) !== null;
  const total = files.reduce((sum, file) => sum + file.size, 0);
  return (
    total > limits.import_total_bytes ||
    (!archive && files.some((file) => file.size > limits.import_file_bytes))
  );
}

// ---------------------------------------------------------------------------
// Races

/** Whether race `race` is to be imported. One deleted here only comes back
 * if asked for. */
export const raceTaken = (
  race: SourceRace,
  without: ReadonlySet<string>,
  again: ReadonlySet<string>,
) => again.has(race.key) || (race.status !== 'deleted' && !without.has(race.key));

/** `draft` with `races` taken or not. */
export function takeRaces(draft: Draft, races: readonly SourceRace[], take: boolean): Draft {
  const keys = new Set(races.map((race) => race.key));
  const without = draft.without.filter((key) => !keys.has(key));
  const again = draft.again.filter((key) => !keys.has(key));
  const wasAgain = new Set(draft.again);
  for (const race of races) {
    // One asked for again no longer reads as deleted in the preview.
    const deleted = race.status === 'deleted' || wasAgain.has(race.key);
    if (take && deleted) again.push(race.key);
    if (!take && !deleted) without.push(race.key);
  }
  return { ...draft, without, again };
}

/** The races of a year. */
export interface RaceYear {
  year: string;
  races: SourceRace[];
}

/** The races whose text (`textOf`) has every word of `query`, by year,
 * the latest first. */
export function racesByYear(
  races: readonly SourceRace[],
  query: string,
  textOf: (race: SourceRace) => string,
): RaceYear[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const years = new Map<string, SourceRace[]>();
  const latest = [...races].sort((a, b) => (a.started_at < b.started_at ? 1 : -1));
  for (const race of latest) {
    if (words.length > 0) {
      const text = textOf(race).toLowerCase();
      if (!words.every((word) => text.includes(word))) continue;
    }
    const year = race.started_at.slice(0, 4);
    const those = years.get(year);
    if (those) those.push(race);
    else years.set(year, [race]);
  }
  return [...years].map(([year, races]) => ({ year, races }));
}

// ---------------------------------------------------------------------------
// Names and tracks

/** What `name` becomes: as chosen, else as proposed. */
export const nameTarget = (draft: Draft, name: SourceName): NameTarget =>
  draft.names[name.key] ?? name.proposal;

/** The names to map: those in the choice (`keys`), and any whose target is
 * still open. */
export const namesToMap = (
  draft: Draft,
  names: readonly SourceName[],
  keys: readonly string[],
): SourceName[] => {
  const chosen = new Set(keys);
  return names.filter((name) => chosen.has(name.key) || isOpen(nameTarget(draft, name)));
};

/** Where a name's target comes from: chosen now, known (from an earlier
 * import, or of the same name here) or only guessed. */
export const nameSource = (draft: Draft, name: SourceName): 'chosen' | 'known' | 'guessed' =>
  name.key in draft.names ? 'chosen' : name.known ? 'known' : 'guessed';

/** The names that `name` may be the same as: not itself, and none that is
 * itself the same as another, so nothing goes in a circle. */
export function namesToJoin(
  draft: Draft,
  names: readonly SourceName[],
  name: SourceName,
): SourceName[] {
  const joined = names.some((other) => {
    const target = nameTarget(draft, other);
    return target.as === 'same_as' && target.name === name.key;
  });
  if (joined) return [];
  return names.filter(
    (other) => other.key !== name.key && nameTarget(draft, other).as !== 'same_as',
  );
}

/** What `track` becomes. Without the kind "tracks" nothing new is made of
 * it, only its name is kept. */
export function trackTarget(draft: Draft, track: SourceTrack): TrackTarget {
  const target = draft.tracks[track.key] ?? track.proposal;
  return target.as === 'new' && !draft.kinds.includes('tracks') ? { as: 'name_only' } : target;
}

/** The tracks to map: those driven on, and unused ones something can be
 * made of; other programs bring examples nobody ever used. */
export const tracksToMap = (tracks: readonly SourceTrack[]): SourceTrack[] =>
  tracks.filter((track) => track.races + track.laps > 0 || track.clear);

/** The milliseconds of a lap time typed in seconds, with a comma or a
 * point; `null` if it is none above 0. */
export function lapTimeMs(typed: string): number | null {
  if (!/^\d+([.,]\d*)?$/.test(typed.trim())) return null;
  const ms = Math.round(Number(typed.trim().replace(',', '.')) * 1000);
  return ms > 0 && ms <= 4_294_967_295 ? ms : null;
}

/** Whether laps of `track` are to count for the records. */
export const countsForRecords = (draft: Draft, track: SourceTrack) =>
  track.key in draft.records && trackTarget(draft, track).as !== 'name_only';

/** Race series are made of races, so they need them. */
export const seriesPossible = (draft: Draft, format: SourceFormat) =>
  format.delivers.includes('series') && draft.kinds.includes('races');

// ---------------------------------------------------------------------------
// The choice

export type ChoiceProblem = 'nothing' | 'period' | 'target' | 'lap_time';

/** Whether whom a name is the same as is still to be picked. */
export const isOpen = (target: NameTarget): boolean =>
  (target.as === 'same_as' && target.name === '') ||
  (target.as === 'existing_driver' && target.driver === 0);

/** What keeps `draft` from being imported; `null`: nothing. */
export function choiceProblem(draft: Draft, content: SourceContent | null): ChoiceProblem | null {
  if (draft.kinds.length === 0) return 'nothing';
  if (draft.from !== '' && draft.to !== '' && draft.from > draft.to) return 'period';
  if (Object.values(draft.names).some(isOpen)) return 'target';
  const typed = (content?.tracks ?? [])
    .filter((track) => countsForRecords(draft, track))
    .map((track) => lapTimeMs(draft.records[track.key]));
  return typed.includes(null) ? 'lap_time' : null;
}

/** `draft` as the service takes it. */
export function choiceOf(
  draft: Draft,
  format: SourceFormat,
  content: SourceContent | null,
): DataImportChoice {
  const kinds = format.delivers.filter(
    (kind) =>
      draft.kinds.includes(kind) &&
      (kind !== 'series' || !format.preview || seriesPossible(draft, format)),
  );
  const days = { kinds, from: draft.from || null, to: draft.to || null };
  if (!format.preview || content === null) return days;
  const records: Record<string, number> = {};
  for (const track of content.tracks) {
    const ms = countsForRecords(draft, track) ? lapTimeMs(draft.records[track.key]) : null;
    if (ms !== null) records[track.key] = ms;
  }
  return {
    ...days,
    drivers: draft.drivers,
    without: draft.without,
    again: draft.again,
    names: draft.names,
    tracks: draft.tracks,
    records,
  };
}

// ---------------------------------------------------------------------------
// Reports

const kindOrder: readonly DataImportKind[] = [
  'races',
  'laps',
  'names',
  'cars',
  'tracks',
  'templates',
  'points_tables',
  'series',
];

/** The kinds in the order every list shows them. */
export const sortedKinds = (kinds: readonly DataImportKind[]) =>
  kindOrder.filter((kind) => kinds.includes(kind));

/** The kinds a report tells of, with their numbers. */
export const reportRows = (report: DataImportReport) =>
  sortedKinds(Object.keys(report.kinds ?? {}) as DataImportKind[]).map((kind) => ({
    kind,
    tally: report.kinds?.[kind] ?? ({} as DataImportTally),
  }));

/** Whether an import would change nothing here. */
export const changesNothing = (report: DataImportReport) =>
  (report.laps ?? 0) === 0 &&
  reportRows(report).every(
    ({ tally }) => !tally.new && !tally.completed && !tally.removed && !tally.changed,
  );

/** The names of `files` to show: the first three, then how many more. */
export function fileNames(files: readonly Pick<File, 'name'>[]): string {
  const names = files.slice(0, 3).map((file) => file.name);
  const more = files.length - names.length;
  return names.join(', ') + (more > 0 ? ` … (+${more})` : '');
}
