// The files of a part made with an editor in a package that has other
// parts (lib/packageChoice.ts): the service gives the files a copy brings
// other names where the package has them already, and a file the editor
// chose must not take a path another part names. The editors of layouts
// and certificate designs move their draft to the paths the part has once
// it is made (`draftMade` in lib/layoutEditor.ts and
// lib/certificateEditor.ts). See docs/development/ui.md, "Packages of
// one's own".

/** The paths `before` (those a part copied names, in its order) became
 * in the copy, `after`: the service gives the files of a part copied into
 * a package other names where the package has them already. Only those
 * renamed; none when the two do not match. */
export function pathRenames(
  before: readonly string[],
  after: readonly string[],
): Map<string, string> {
  const renames = new Map<string, string>();
  if (before.length !== after.length) return renames;
  before.forEach((path, index) => {
    if (after[index] !== path) renames.set(path, after[index]);
  });
  return renames;
}

/** `value` with every text that is a path of `renames` its new path. */
export function withPaths<T>(value: T, renames: ReadonlyMap<string, string>): T {
  if (renames.size === 0) return value;
  const walk = (item: unknown): unknown => {
    if (typeof item === 'string') return renames.get(item) ?? item;
    if (Array.isArray(item)) return item.map(walk);
    if (item !== null && typeof item === 'object') {
      return Object.fromEntries(Object.entries(item).map(([key, each]) => [key, walk(each)]));
    }
    return item;
  };
  return walk(value) as T;
}

/** `path` if no path of `taken` (in lower case) is it in any case, else
 * the first of `<stem>-2.<ext>`, `<stem>-3.<ext>`, … that is free. */
export function freeName(path: string, taken: ReadonlySet<string>): string {
  if (!taken.has(path.toLowerCase())) return path;
  const slash = path.lastIndexOf('/');
  const folder = path.slice(0, slash + 1);
  const name = path.slice(slash + 1);
  const dot = name.lastIndexOf('.');
  const [stem, extension] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
  for (let n = 2; ; n++) {
    const free = `${folder}${stem}-${n}${extension}`;
    if (!taken.has(free.toLowerCase())) return free;
  }
}

/** What a draft of a part with files holds of them. */
export interface DraftFiles<A> {
  /** Where the saved files are served, by path. */
  saved: Record<string, string>;
  /** The files chosen since, by the path saving puts them at. */
  added: Record<string, A>;
  /** The paths the package's other parts name. */
  others?: string[];
}

/** The files of a draft once its part was made (`made`, its files and
 * the other parts' as the service gives them): the saved ones the part
 * has now, the ones chosen at paths no file of the package has (moved
 * where one has), and the renames of both (`pathRenames` of the part
 * copied, `copied` and `madeNamed` the paths it named before and now). */
export function filesMade<A>(
  draft: DraftFiles<A>,
  made: { files: Record<string, string>; other_files: string[] },
  copied: readonly string[] | null,
  madeNamed: readonly string[],
): DraftFiles<A> & { renames: Map<string, string> } {
  const renames = copied === null ? new Map<string, string>() : pathRenames(copied, madeNamed);
  const taken = new Set(
    [...Object.keys(made.files), ...made.other_files].map((path) => path.toLowerCase()),
  );
  const added: Record<string, A> = {};
  for (const [path, file] of Object.entries(draft.added)) {
    const free = freeName(path, taken);
    if (free !== path) renames.set(path, free);
    taken.add(free.toLowerCase());
    added[free] = file;
  }
  return { saved: { ...made.files }, added, others: [...made.other_files], renames };
}
