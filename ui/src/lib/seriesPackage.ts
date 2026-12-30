// Taking over the package of a series (SeriesPackageImport.svelte), what
// needs neither the service nor the page: who of the package is who here,
// what is still open, and how the preview is told, what needs a decision
// first.

import type {
  Car,
  Driver,
  MatchKind,
  SeriesPackageChoices,
  SeriesPackageContent,
  SeriesPackageItem,
  SeriesPackagePreview,
  SeriesPackageSide,
  SeriesPackageUnknown,
  Team,
} from './api';

/** What stands for the id of the series in the address of the import when
 * it was not opened on the page of one. */
export const ANY_SERIES = 'new';

export const packageSteps = ['file', 'match', 'preview'] as const;
export type PackageStep = (typeof packageSteps)[number];

export const matchKinds: readonly MatchKind[] = ['drivers', 'cars', 'teams'];

/** The kinds of a preview, in the order they are shown. */
export const itemKinds = [
  'series',
  'days',
  'results',
  'drivers',
  'cars',
  'teams',
  'race_profiles',
] as const;
export type ItemKind = (typeof itemKinds)[number];

/** Who and what there is here to choose from. */
export interface Here {
  drivers: readonly Driver[];
  cars: readonly Car[];
  teams: readonly Team[];
}

/** What was chosen by hand, everything of the package by its UUID; the rest
 * goes as suggested. */
export interface Choices {
  /** Who somebody is here: an id, or `null` for a new one. */
  matches: Readonly<Record<MatchKind, Readonly<Record<string, number | null>>>>;
  conflicts: Readonly<Record<string, SeriesPackageSide>>;
  leaveOut: readonly string[];
  takeDeleted: readonly string[];
}

export const newChoices = (): Choices => ({
  matches: { drivers: {}, cars: {}, teams: {} },
  conflicts: {},
  leaveOut: [],
  takeDeleted: [],
});

/** Whether anything was chosen by hand. */
export const anyChosen = ({ matches, conflicts, leaveOut, takeDeleted }: Choices): boolean =>
  matchKinds.some((kind) => Object.keys(matches[kind]).length > 0) ||
  Object.keys(conflicts).length + leaveOut.length + takeDeleted.length > 0;

// ---------------------------------------------------------------------------
// Who is who

/** Whether anybody or anything of the package is not known here. */
export const anyUnknown = (content: SeriesPackageContent): boolean =>
  matchKinds.some((kind) => content[kind].length > 0);

/** The steps for `content`; `null` while there is none. */
export const stepsFor = (content: SeriesPackageContent | null): readonly PackageStep[] =>
  content === null || anyUnknown(content)
    ? packageSteps
    : packageSteps.filter((step) => step !== 'match');

/** Who `item` is here: an id, `null` for a new one, `undefined` while that
 * is open. */
export function targetOf(
  choices: Choices,
  kind: MatchKind,
  item: SeriesPackageUnknown,
): number | null | undefined {
  const chosen = choices.matches[kind][item.uuid];
  if (chosen !== undefined) return chosen;
  return item.open ? undefined : item.suggested;
}

/** The unknown of a kind by what they ask of whoever takes them over. A
 * choice moves none to another group, so no row goes away under the
 * mouse. */
export interface MatchGroups {
  /** Nobody can tell who they are. */
  open: SeriesPackageUnknown[];
  /** Somebody here has the same name. */
  found: SeriesPackageUnknown[];
  /** Nobody here has, but somebody comes close. */
  alike: SeriesPackageUnknown[];
  /** Nobody here comes close. */
  fresh: SeriesPackageUnknown[];
}

/** By their names, as a list of people is read. */
const byName = <T extends { name: string }>(items: readonly T[]): T[] =>
  [...items].sort((a, b) => a.name.localeCompare(b.name));

/** `like` gives who here comes close to one (`lookalikes`). */
export function matchGroups(
  items: readonly SeriesPackageUnknown[],
  like: (item: SeriesPackageUnknown) => readonly unknown[],
): MatchGroups {
  const sorted = byName(items);
  const fresh = sorted.filter((item) => !item.open && item.suggested === null);
  return {
    open: sorted.filter((item) => item.open),
    found: sorted.filter((item) => !item.open && item.suggested !== null),
    alike: fresh.filter((item) => like(item).length > 0),
    fresh: fresh.filter((item) => like(item).length === 0),
  };
}

/** A name to compare: without case, accents and the order of its words. */
const plain = (name: string) =>
  name
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .sort()
    .join(' ');

/** How many letters to change, add or take away until `a` is `b`. */
function editsBetween(a: string, b: string): number {
  let row = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const next = [i];
    for (let j = 1; j <= b.length; j++) {
      const same = a[i - 1] === b[j - 1] ? 0 : 1;
      next[j] = Math.min(row[j] + 1, next[j - 1] + 1, row[j - 1] + same);
    }
    row = next;
  }
  return row[b.length];
}

/** Whether two names may be one spelled in two ways. Short ones differ by
 * less, as "GT 1" and "GT 2" do. */
function closeNames(a: string, b: string): boolean {
  const [one, other] = [plain(a), plain(b)];
  const length = Math.min(one.length, other.length);
  return editsBetween(one, other) <= (length < 6 ? 0 : length < 10 ? 1 : 2);
}

/** Who of `here` may be `item` of the package under another name: named by
 * the service, spelled nearly alike or born on the same day. The service
 * suggests only the same name, so these are for whoever looks. */
export const lookalikes = <T extends { id: number; name: string; birth_date?: string | null }>(
  item: SeriesPackageUnknown,
  here: readonly T[],
): T[] =>
  here.filter(
    (each) =>
      item.candidates.some((candidate) => candidate.id === each.id) ||
      (item.traits.birth_date != null && item.traits.birth_date === each.birth_date) ||
      closeNames(item.name, each.name),
  );

/** Those of `items` that are the same one here as another: by UUID, the
 * names of the others. */
export function clashes(
  choices: Choices,
  kind: MatchKind,
  items: readonly SeriesPackageUnknown[],
): Map<string, string[]> {
  const by = new Map<number, SeriesPackageUnknown[]>();
  for (const item of items) {
    const target = targetOf(choices, kind, item);
    if (target != null) by.set(target, [...(by.get(target) ?? []), item]);
  }
  const found = new Map<string, string[]>();
  for (const same of by.values()) {
    if (same.length < 2) continue;
    for (const item of same) {
      found.set(
        item.uuid,
        same.filter((other) => other !== item).map((other) => other.name),
      );
    }
  }
  return found;
}

/** What keeps the matching from being done. */
export interface MatchProblem {
  /** How many are still open. */
  open: number;
  /** The kind all of those are of; `null`: of several, or none is open. */
  kind: MatchKind | null;
  /** Whether two are the same one here. */
  twice: boolean;
}

/** `null` once everybody is somebody, and nobody twice. */
export function matchProblem(content: SeriesPackageContent, choices: Choices): MatchProblem | null {
  let open = 0;
  const kinds: MatchKind[] = [];
  let twice = false;
  for (const kind of matchKinds) {
    const here = content[kind].filter((item) => targetOf(choices, kind, item) === undefined);
    if (here.length > 0) kinds.push(kind);
    open += here.length;
    twice ||= clashes(choices, kind, content[kind]).size > 0;
  }
  return open === 0 && !twice ? null : { open, kind: kinds.length === 1 ? kinds[0] : null, twice };
}

const without = <T>(of: Readonly<Record<string, T>>, key: string): Record<string, T> =>
  Object.fromEntries(Object.entries(of).filter(([own]) => own !== key));

/** `choices` with `uuid` being `target` here. What was chosen for them as
 * somebody else goes. */
export const withMatch = (
  choices: Choices,
  kind: MatchKind,
  uuid: string,
  target: number | null,
): Choices => ({
  matches: { ...choices.matches, [kind]: { ...choices.matches[kind], [uuid]: target } },
  conflicts: without(choices.conflicts, uuid),
  leaveOut: choices.leaveOut.filter((each) => each !== uuid),
  takeDeleted: choices.takeDeleted.filter((each) => each !== uuid),
});

/** `choices` without who is known by now or no longer here: after
 * something here changed. */
export function fittingChoices(
  choices: Choices,
  content: SeriesPackageContent,
  here: Here,
): Choices {
  const fitting = (kind: MatchKind) => {
    const unknown = new Set(content[kind].map((item) => item.uuid));
    const ids = new Set(here[kind].map((each) => each.id));
    return Object.fromEntries(
      Object.entries(choices.matches[kind]).filter(
        ([uuid, target]) => unknown.has(uuid) && (target === null || ids.has(target)),
      ),
    );
  };
  return {
    ...choices,
    matches: { drivers: fitting('drivers'), cars: fitting('cars'), teams: fitting('teams') },
  };
}

/** `list` with `uuid` in it or not. */
export const withOrWithout = (list: readonly string[], uuid: string, on: boolean): string[] =>
  on ? [...list.filter((each) => each !== uuid), uuid] : list.filter((each) => each !== uuid);

/** The choices as the service takes them: everybody as shown, whether
 * chosen or suggested. */
export function choicesOf(content: SeriesPackageContent, choices: Choices): SeriesPackageChoices {
  const targets = (kind: MatchKind) => {
    const all: Record<string, number | null> = {};
    for (const item of content[kind]) {
      const target = targetOf(choices, kind, item);
      if (target !== undefined) all[item.uuid] = target;
    }
    return all;
  };
  return {
    drivers: targets('drivers'),
    cars: targets('cars'),
    teams: targets('teams'),
    conflicts: { ...choices.conflicts },
    leave_out: [...choices.leaveOut],
    take_deleted: [...choices.takeDeleted],
  };
}

// ---------------------------------------------------------------------------
// The preview

/** Something of a preview, with its kind. */
export interface Told {
  kind: ItemKind;
  item: SeriesPackageItem;
}

const itemsOf = (preview: SeriesPackagePreview, kind: ItemKind): readonly SeriesPackageItem[] =>
  kind === 'series' ? [preview.series] : preview[kind];

/** Everything of the kinds in their order. */
const allOf = (preview: SeriesPackagePreview): Told[] =>
  itemKinds.flatMap((kind) => itemsOf(preview, kind).map((item) => ({ kind, item })));

/** What was changed on both sides. */
export const conflictsOf = (preview: SeriesPackagePreview): Told[] =>
  itemKinds.flatMap((kind) =>
    inOrder(
      kind,
      itemsOf(preview, kind).filter(({ status }) => status === 'conflict'),
    ).map((item) => ({ kind, item })),
  );

/** What was deleted here and is in the package. */
export const deletedOf = (preview: SeriesPackagePreview): Told[] =>
  allOf(preview).filter(({ item }) => item.status === 'deleted');

/** The rest of a kind: what happens by itself. */
export interface RestGroup {
  kind: ItemKind;
  /** What is new, changed or stays as it is here. */
  items: SeriesPackageItem[];
  /** How many of them are taken over as new, changed, left out by hand,
   * and stay as they are here. */
  fresh: number;
  updated: number;
  leftOut: number;
  kept: number;
  /** How many are the same on both sides: only counted. */
  unchanged: number;
}

/** Race days and results stay in the order they are driven in. */
const inOrder = (kind: ItemKind, items: SeriesPackageItem[]) =>
  kind === 'days' || kind === 'results' ? items : byName(items);

export function restOf(preview: SeriesPackagePreview): RestGroup[] {
  return (
    itemKinds
      .map((kind) => {
        const all = itemsOf(preview, kind).filter(
          ({ status }) => status !== 'conflict' && status !== 'deleted',
        );
        const count = (fits: (item: SeriesPackageItem) => boolean) => all.filter(fits).length;
        return {
          kind,
          items: inOrder(
            kind,
            all.filter(({ status }) => status !== 'unchanged'),
          ),
          fresh: count(({ status, taken }) => status === 'new' && taken),
          updated: count(({ status }) => status === 'updated'),
          leftOut: count(({ status, taken }) => status === 'new' && !taken),
          kept: count(({ status }) => status === 'kept'),
          unchanged: count(({ status }) => status === 'unchanged'),
        };
      })
      // That the series itself is the same goes without saying.
      .filter(
        ({ kind, items, unchanged }) => items.length + (kind === 'series' ? 0 : unchanged) > 0,
      )
  );
}

/** Whether `item` may be left out, or is taken anyway. The results of a
 * race day go with it, and the series is what it is all about. */
export const mayLeaveOut = ({ kind, item }: Told): boolean =>
  item.status === 'new' && !item.required && kind !== 'series' && kind !== 'results';

/** How many of each kind are new here afterwards, how many things change,
 * and how many conflicts there are. */
export interface Sums {
  fresh: Partial<Record<ItemKind, number>>;
  updated: number;
  conflicts: number;
}

export function sumsOf(preview: SeriesPackagePreview): Sums {
  const sums: Sums = { fresh: {}, updated: 0, conflicts: 0 };
  for (const { kind, item } of allOf(preview)) {
    if (item.status === 'conflict') sums.conflicts++;
    else if (item.status === 'updated' && item.taken) sums.updated++;
    else if ((item.status === 'new' || item.status === 'deleted') && item.taken) {
      sums.fresh[kind] = (sums.fresh[kind] ?? 0) + 1;
    }
  }
  return sums;
}

/** The sums of an import made. */
export function sumsDone(counts: Readonly<Record<string, { new: number; updated: number }>>): Sums {
  const sums: Sums = { fresh: {}, updated: 0, conflicts: 0 };
  for (const kind of itemKinds) {
    const tally = counts[kind];
    if (tally === undefined) continue;
    if (tally.new > 0) sums.fresh[kind] = tally.new;
    sums.updated += tally.updated;
  }
  return sums;
}

/** Whether nothing here changes. */
export const nothingToDo = ({ fresh, updated, conflicts }: Sums): boolean =>
  Object.keys(fresh).length === 0 && updated === 0 && conflicts === 0;
