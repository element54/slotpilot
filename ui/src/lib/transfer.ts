// Moving data in and out: profile files, roster files of drivers or of
// cars, and backups. Mirrors the clash rules of
// crates/slotpilot-store/src/roster_file.rs and profile_api.rs.

/** Whether two names count as the same driver, car or profile: ignoring
 * case and extra spaces. */
export function sameName(a: string, b: string): boolean {
  return nameKey(a) === nameKey(b);
}

/** The key two names clash on. */
function nameKey(name: string): string {
  return name.trim().split(/\s+/).join(' ').toLowerCase();
}

/** The id a profile file is imported under: its file name without
 * `.json`, made safe as a file name; `null` if nothing is left. */
export function profileIdFromFileName(fileName: string): string | null {
  const id = fileName
    .replace(/\.json$/i, '')
    .replace(/[/\\:*?"<>|\u0000-\u001f\u007f]/g, '-')
    .replace(/^\.+/, '')
    .replace(/[. ]+$/, '');
  return id === '' ? null : id.slice(0, 100);
}

/** How a profile file is imported. */
export interface ProfileImport {
  /** The id it is saved under. */
  id: string;
  name: string;
  /** The id of the profile it clashes with (same id, else same name);
   * replacing saves it under that id. */
  clash: string | null;
}

/** How to import the profile file `fileName` with `profile`, given the
 * profiles there are. */
export function planProfileImport(
  fileName: string,
  profile: { name: string },
  existing: { id: string; profile: { name: string } }[],
): ProfileImport {
  const id = profileIdFromFileName(fileName) ?? 'imported';
  const clash =
    existing.find((other) => other.id === id) ??
    existing.find((other) => sameName(other.profile.name, profile.name));
  return { id, name: profile.name, clash: clash?.id ?? null };
}

/** The error an import of several files shows: the files refused before
 * (`refused`, `null` for none) stay said after the others went in, behind
 * what the import did (`done`) or the error it ended with (`error`). */
export function importError(
  error: string | null,
  done: string,
  refused: string | null,
): string | null {
  return refused === null ? error : `${error ?? done} ${refused}`;
}

/** Drivers or cars: each kind is exported and imported on its own, in a
 * file format of its own (`slotpilot.drivers`, `slotpilot.cars`). */
export type RosterKind = 'drivers' | 'cars';

/** The versions this version reads: drivers files had one `name` per
 * driver in version 1. */
const READ_VERSIONS: Record<RosterKind, readonly unknown[]> = { drivers: [1, 2], cars: [1] };

/** The names in `file` on one line, if it is a file of `kind` this version
 * reads; the service checks the rest. */
export function rosterNames(kind: RosterKind, file: unknown): string[] | null {
  if (typeof file !== 'object' || file === null) return null;
  const { format, version, [kind]: items } = file as Record<string, unknown>;
  if (format !== `slotpilot.${kind}` || !READ_VERSIONS[kind].includes(version)) return null;
  if (!Array.isArray(items)) return null;
  const parts = kind === 'drivers' && version !== 1 ? ['first_name', 'last_name'] : ['name'];
  return items.map((item: Record<string, unknown> | null) =>
    parts
      .flatMap((part) => String(item?.[part] ?? '').split(/\s+/))
      .filter(Boolean)
      .join(' '),
  );
}

/** A driver or car in the file whose name exists already. */
export interface Clash {
  /** Unique per name, ignoring case. */
  key: string;
  name: string;
}

export type ClashChoice = 'skip' | 'replace';

/** The names in a roster file that exist already among `known`, each name
 * once. */
export function rosterClashes(names: string[], known: { name: string }[]): Clash[] {
  const clashes: Clash[] = [];
  for (const name of names) {
    const key = nameKey(name);
    if (known.some((other) => sameName(other.name, name)) && !clashes.some((c) => c.key === key))
      clashes.push({ key, name });
  }
  return clashes;
}

/** The same choice for every clash. */
export function allChoices(
  clashes: { key: string }[],
  choice: ClashChoice,
): Record<string, ClashChoice> {
  return Object.fromEntries(clashes.map((clash) => [clash.key, choice]));
}

/** The names to replace, as the import sends them; any other clash is
 * skipped. */
export function replaceList(clashes: Clash[], choices: Record<string, ClashChoice>): string[] {
  return clashes.filter((clash) => choices[clash.key] === 'replace').map((clash) => clash.name);
}

/** Whether a backup can be restored now, or what is missing. */
type RestoreState = 'ready' | 'no_file' | 'unconfirmed' | 'not_in_setup' | 'busy';

export function backupState(state: {
  file: boolean;
  confirmed: boolean;
  inSetup: boolean;
  busy: boolean;
}): RestoreState {
  if (state.busy) return 'busy';
  if (!state.inSetup) return 'not_in_setup';
  if (!state.file) return 'no_file';
  if (!state.confirmed) return 'unconfirmed';
  return 'ready';
}

/** How long a text offered for download stays in memory: the browser
 * reads it after the click, not during it. */
export const DOWNLOAD_KEPT_MS = 1_000;

/** Offers `text` as a file to download. */
export function downloadText(fileName: string, text: string, type = 'application/json') {
  const url = URL.createObjectURL(new Blob([text], { type }));
  downloadUrl(url, fileName);
  setTimeout(() => URL.revokeObjectURL(url), DOWNLOAD_KEPT_MS);
}

/** Downloads what `url` gives as a file named `fileName` (a link of the
 * service, such as a backup, or an object URL). */
export function downloadUrl(url: string, fileName: string) {
  const link = document.createElement('a');
  link.href = url;
  link.download = fileName;
  link.click();
}
