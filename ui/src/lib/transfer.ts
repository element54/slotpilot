// Moving data in and out: profile files, the roster file of drivers and
// cars, and backups. Mirrors the clash rules of
// crates/slotpilot-store/src/roster_file.rs and profile_api.rs.

/** Whether two names count as the same driver, car or profile: ignoring
 * case and outer spaces. */
export function sameName(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase()
}

/** The id a profile file is imported under: its file name without
 * `.json`, made safe as a file name; `null` if nothing is left. */
export function profileIdFromFileName(fileName: string): string | null {
  const id = fileName
    .replace(/\.json$/i, '')
    .replace(/[/\\:*?"<>|\u0000-\u001f\u007f]/g, '-')
    .replace(/^\.+/, '')
    .replace(/[. ]+$/, '')
  return id === '' ? null : id.slice(0, 100)
}

/** How a profile file is imported. */
export interface ProfileImport {
  /** The id it is saved under. */
  id: string
  name: string
  /** The id of the profile it clashes with (same id, else same name);
   * replacing saves it under that id. */
  clash: string | null
}

/** How to import the profile file `fileName` with `profile`, given the
 * profiles there are. */
export function planProfileImport(
  fileName: string,
  profile: { name: string },
  existing: { id: string; profile: { name: string } }[],
): ProfileImport {
  const id = profileIdFromFileName(fileName) ?? 'imported'
  const clash =
    existing.find((other) => other.id === id) ??
    existing.find((other) => sameName(other.profile.name, profile.name))
  return { id, name: profile.name, clash: clash?.id ?? null }
}

/** The names in a roster file. */
export interface RosterNames {
  drivers: string[]
  cars: string[]
}

/** The names of the drivers and cars in a roster file, if `file` is one
 * this version reads; the service checks the rest. */
export function rosterNames(file: unknown): RosterNames | null {
  if (typeof file !== 'object' || file === null) return null
  const { format, version, drivers, cars } = file as Record<string, unknown>
  if (format !== 'slotpilot.roster' || version !== 1) return null
  if (!Array.isArray(drivers) || !Array.isArray(cars)) return null
  const names = (items: unknown[]) =>
    items.map((item) => String((item as { name?: unknown } | null)?.name ?? ''))
  return { drivers: names(drivers), cars: names(cars) }
}

/** A driver or car in the file whose name exists already. */
export interface Clash {
  /** Unique per kind and name, ignoring case. */
  key: string
  kind: 'driver' | 'car'
  name: string
}

export type ClashChoice = 'skip' | 'replace'

/** The drivers and cars of a roster file whose names exist already, each
 * name once. */
export function rosterClashes(
  names: RosterNames,
  drivers: { name: string }[],
  cars: { name: string }[],
): Clash[] {
  const clashes: Clash[] = []
  const add = (kind: Clash['kind'], name: string, known: { name: string }[]) => {
    const key = `${kind}:${name.trim().toLowerCase()}`
    if (known.some((other) => sameName(other.name, name)) && !clashes.some((c) => c.key === key))
      clashes.push({ key, kind, name })
  }
  for (const name of names.drivers) add('driver', name, drivers)
  for (const name of names.cars) add('car', name, cars)
  return clashes
}

/** The same choice for every clash. */
export function allChoices(
  clashes: { key: string }[],
  choice: ClashChoice,
): Record<string, ClashChoice> {
  return Object.fromEntries(clashes.map((clash) => [clash.key, choice]))
}

/** The names to replace, as the import sends them; any other clash is
 * skipped. */
export function replaceLists(
  clashes: Clash[],
  choices: Record<string, ClashChoice>,
): { drivers: string[]; cars: string[] } {
  const chosen = (kind: Clash['kind']) =>
    clashes
      .filter((clash) => clash.kind === kind && choices[clash.key] === 'replace')
      .map((clash) => clash.name)
  return { drivers: chosen('driver'), cars: chosen('car') }
}

/** Whether a backup can be restored now, or what is missing. */
export type RestoreState = 'ready' | 'no_file' | 'unconfirmed' | 'not_in_setup' | 'busy'

export function backupState(state: {
  file: boolean
  confirmed: boolean
  inSetup: boolean
  busy: boolean
}): RestoreState {
  if (state.busy) return 'busy'
  if (!state.inSetup) return 'not_in_setup'
  if (!state.file) return 'no_file'
  if (!state.confirmed) return 'unconfirmed'
  return 'ready'
}

/** Offers `text` as a file to download. */
export function downloadText(fileName: string, text: string, type = 'application/json') {
  const url = URL.createObjectURL(new Blob([text], { type }))
  const link = document.createElement('a')
  link.href = url
  link.download = fileName
  link.click()
  setTimeout(() => URL.revokeObjectURL(url), 1_000)
}
