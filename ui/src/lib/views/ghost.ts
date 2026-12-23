// The ghost of the driver views (cockpit, columns, phone): a bar per lane
// that fills in the time of a reference lap, as if a ghost car drove it,
// with the gap to it at every timing point and at start/finish. SlotPilot
// knows where a car is only there, so the ghost runs on the clock of the
// lap under way (`Standing.lap_clock`, from its pass at start/finish) and
// compares at each pass. Only in practice and qualifying, off by default,
// switched on per display with the reference to drive against.

import { shownName } from '../driverNames';
import type { GhostLaps } from '../api';
import type { SessionKind, Snapshot, Standing } from '../protocol';
import { viewEntry, type ViewId } from './directory';

/** What a display drives its ghost against: off, or the own best lap of
 * the run, the own best on the track (saved runs and this one), or the
 * track record. */
export const ghostModes = ['off', 'run', 'track', 'record'] as const;
export type GhostMode = (typeof ghostModes)[number];
export type GhostSource = Exclude<GhostMode, 'off'>;

/** The reference offered first when a display switches the ghost on. */
export const defaultGhostSource: GhostSource = 'track';

/** Reads a link's `ghost` parameter or a preset's field; off unless it
 * names a reference. */
export function ghostFrom(value: unknown): GhostMode {
  return (ghostModes as readonly unknown[]).includes(value) ? (value as GhostMode) : 'off';
}

/** Whether a view may show the ghost (`ghost` in the directory): those
 * for the drivers. */
export function hasGhost(view: ViewId): boolean {
  return viewEntry(view)?.ghost ?? false;
}

/** Whether a run has the ghost: practice and qualifying. */
export function ghostRuns(kind: SessionKind): boolean {
  return kind === 'practice' || kind === 'qualifying';
}

/** What a view needs for its ghost: the reference chosen and the saved
 * laps of the track (`null` until loaded, or if they cannot be). */
export interface GhostSetup {
  source: GhostSource;
  laps: GhostLaps | null;
}

/** A lap to drive against: its time and its sector times by sector
 * (`null` not timed; empty when none was). */
export interface ReferenceLap {
  timeMs: number;
  sectorsMs: readonly (number | null)[];
  /** Who drove it, for the track record. */
  holder: string | null;
}

/** The reference the ghost drives, and which one it is. */
export interface GhostReference extends ReferenceLap {
  source: GhostSource;
}

/** The references in the order a missing one falls back to the next. */
const fallback: readonly GhostSource[] = ['track', 'run', 'record'];

/** The references to try for `source`, it first, then the next in turn. */
export function fallbackOrder(source: GhostSource): GhostSource[] {
  const start = fallback.indexOf(source);
  return fallback.map((_, index) => fallback[(start + index) % fallback.length]);
}

/** The reference for `source`, else the next that exists; `null` if none
 * does. */
export function chooseReference(
  source: GhostSource,
  laps: Partial<Record<GhostSource, ReferenceLap | null>>,
): GhostReference | null {
  for (const candidate of fallbackOrder(source)) {
    const lap = laps[candidate];
    if (lap) return { ...lap, source: candidate };
  }
  return null;
}

/** The faster of two laps; of equal times the first. */
function faster(a: ReferenceLap | null, b: ReferenceLap | null): ReferenceLap | null {
  if (a === null) return b;
  if (b === null) return a;
  return b.timeMs < a.timeMs ? b : a;
}

/** The name of the driver on lane `lane` of the snapshot, if any. */
const driverName = (snapshot: Pick<Snapshot, 'track'>, lane: number) => {
  const driver = snapshot.track.lanes[lane]?.driver;
  return driver ? shownName(driver) : null;
};

/** The references of `standing` (by its lane's driver): its best lap of
 * the run, its best on the track (saved or in this run) and the track
 * record (saved or in this run). With `before`, as they were before the
 * last lap: its own best then, should the last lap have set it. */
export function referenceLaps(
  snapshot: Pick<Snapshot, 'track' | 'standings'>,
  standing: Standing,
  saved: GhostLaps | null,
  before = false,
): Record<GhostSource, ReferenceLap | null> {
  const name = driverName(snapshot, standing.lane);
  const ownBest = (entry: Standing): ReferenceLap | null => {
    const setByLast =
      before &&
      entry === standing &&
      entry.last_lap_ms !== null &&
      entry.last_lap_ms === entry.best_lap_ms;
    if (setByLast) {
      const previous = entry.previous_best_lap_ms;
      return previous === null ? null : { timeMs: previous, sectorsMs: [], holder: name };
    }
    if (entry.best_lap_ms === null) return null;
    return {
      timeMs: entry.best_lap_ms,
      sectorsMs: entry.best_sectors_ms ?? [],
      holder: driverName(snapshot, entry.lane),
    };
  };
  const run = ownBest(standing);
  const driver = snapshot.track.lanes[standing.lane]?.driver?.id ?? null;
  const savedOwn = driver === null ? null : saved?.drivers.find((lap) => lap.driver?.id === driver);
  const fromSaved = (lap: GhostLaps['drivers'][number] | null | undefined): ReferenceLap | null =>
    lap
      ? {
          timeMs: lap.time_ms,
          sectorsMs: lap.sectors_ms,
          holder: lap.driver ? shownName(lap.driver) : null,
        }
      : null;
  // Without a driver there is no own best on the track.
  const track = driver === null ? null : faster(fromSaved(savedOwn), run);
  let record = fromSaved(saved?.record);
  for (const entry of snapshot.standings) {
    if (!entry.disqualified) record = faster(record, ownBest(entry));
  }
  return { run, track, record };
}

/** The reference `standing` drives against for `source` (`reference`),
 * and the one its last lap compares to (`before`): the same kind as it was
 * before that lap, or none should that kind not have been there then (the
 * first lap timed in the run against "best in the run"), so that the gap
 * at start/finish never compares with another reference than the bar
 * names. */
export function ghostReferences(
  source: GhostSource,
  snapshot: Pick<Snapshot, 'track' | 'standings'>,
  standing: Standing,
  saved: GhostLaps | null,
): { reference: GhostReference | null; before: GhostReference | null } {
  const reference = chooseReference(source, referenceLaps(snapshot, standing, saved));
  const earlier = chooseReference(source, referenceLaps(snapshot, standing, saved, true));
  const before = reference !== null && earlier?.source === reference.source ? earlier : null;
  return { reference, before };
}

/** The time from the start of a lap to each timing point (point 1 first)
 * as `sectorsMs` gives it, for a lane with `points` timing points; `null`
 * where a sector before it was not timed. */
export function referenceSplits(
  sectorsMs: readonly (number | null)[],
  points: number,
): (number | null)[] {
  const splits: (number | null)[] = [];
  let sum: number | null = 0;
  for (let point = 0; point < points; point++) {
    const sector = sectorsMs[point] ?? null;
    sum = sum === null || sector === null ? null : sum + sector;
    splits.push(sum);
  }
  return splits;
}

/** The latest comparison with the ghost: at timing point `point` (from 1)
 * of the lap under way, at start/finish for the last lap (`line`), or
 * running on after the ghost has finished its lap (`late`). `ms` is the
 * driver's time less the ghost's: below zero ahead. */
export interface GhostGap {
  ms: number;
  at: 'point' | 'line' | 'late';
  point: number | null;
}

/** What the ghost's bar shows of a driver at a moment. */
export interface GhostState {
  /** How far round its lap the ghost is, 0 to 1; `null` while no lap
   * is timed (before the first pass, after a pause until the next). */
  progress: number | null;
  /** Where the timing points lie on the ghost's lap, 0 to 1, by point
   * (`null` where the reference has no split). */
  marks: (number | null)[];
  /** Where the driver was last seen on the lap, as the ghost's share of
   * its lap there: 0 at start/finish; `null` without a lap timed. */
  driverAt: number | null;
  gap: GhostGap | null;
}

/** The ghost of `standing` against `reference`, `sinceMs` after the
 * snapshot (0 unless the run is running): the bar from the lap under
 * way, the gap of the latest pass. `last` is the reference as it was
 * before the last lap, to which that lap compares. */
export function ghostState(
  standing: Pick<Standing, 'last_lap_ms' | 'lap_clock'>,
  reference: ReferenceLap,
  last: ReferenceLap | null,
  sinceMs = 0,
): GhostState {
  const clock = standing.lap_clock ?? null;
  const points = clock?.splits_ms.length ?? 0;
  const splits = referenceSplits(reference.sectorsMs, points);
  const marks = splits.map((split) => (split === null ? null : split / reference.timeMs));
  const running = clock?.running_ms ?? null;
  if (clock === null || running === null) {
    return { progress: null, marks, driverAt: null, gap: lineGap(standing, last) };
  }
  const now = running + Math.max(0, sinceMs);
  const progress = Math.min(1, Math.max(0, now / reference.timeMs));
  let gap: GhostGap | null = null;
  let driverAt = 0;
  for (const [index, split] of clock.splits_ms.entries()) {
    const ghost = splits[index];
    if (split === null || ghost === null) continue;
    gap = { ms: split - ghost, at: 'point', point: index + 1 };
    driverAt = ghost / reference.timeMs;
  }
  const late = Math.round(now - reference.timeMs);
  if (late > 0 && (gap === null || gap.ms < late)) gap = { ms: late, at: 'late', point: null };
  return { progress, marks, driverAt, gap: gap ?? lineGap(standing, last) };
}

/** The last lap against the reference before it, if it was timed whole. */
function lineGap(
  standing: Pick<Standing, 'last_lap_ms' | 'lap_clock'>,
  last: ReferenceLap | null,
): GhostGap | null {
  if (!standing.lap_clock?.last_whole || standing.last_lap_ms === null || last === null) {
    return null;
  }
  return { ms: standing.last_lap_ms - last.timeMs, at: 'line', point: null };
}

/** How long a view lets its ghost run on after a snapshot, should the
 * next be late (a lost connection): then it stands. */
export const GHOST_RUN_ON_MS = 1_000;
