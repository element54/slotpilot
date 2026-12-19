// The block `sectors`: the sector times of each lane the display shows, in
// practice and qualifying, where the snapshot tells the lap under way with
// its timing points (`Standing.lap_clock`, as the ghost reads it). A line
// per lane: the sectors of the lap under way as they are driven, the
// others of the lap before still faded; below it, if wished, those of the
// driver's best lap (`Standing.best_sectors_ms`). A sector at least as
// fast as the best lap of every lane had it is marked as the fastest lap
// is, one at least as fast as the driver's own best lap as a personal
// best. The last sector ends at start/finish, which ends the lap, so the
// block keeps the splits it saw of the lap under way to tell the sectors
// of a lap done (`followSectors`).

import type { FormDescription } from '../form/described';
import type { SessionKind, Standing } from '../protocol';
import { switchSetting } from './settings';

/** Its own settings: the sectors of the best lap. */
export const sectorsSettings: FormDescription = [switchSetting('best', 'blocks.sectors.best')];

/** Whether a run tells sector times as they are driven: practice and
 * qualifying. */
export function sectorsRun(kind: SessionKind): boolean {
  return kind === 'practice' || kind === 'qualifying';
}

type Times = readonly (number | null)[];

/** The sector times of a lap from its splits (the time from the lap's
 * start at each timing point), `null` for one not timed; with the time of
 * the whole lap, the last sector up to start/finish too. */
export function sectorTimes(splits: Times, lapMs?: number | null): (number | null)[] {
  const sectors = splits.map((split, index) => {
    const before = index === 0 ? 0 : splits[index - 1];
    return split === null || before === null ? null : split - before;
  });
  if (lapMs === undefined) return sectors;
  const last = splits.length === 0 ? null : splits[splits.length - 1];
  return [...sectors, lapMs === null || last === null ? null : lapMs - last];
}

/** What the block keeps of a lane: its laps and the splits of the lap
 * under way at the last snapshot, and the sectors of the lap before. */
export interface SeenSectors {
  laps: number;
  splits: Times;
  last: Times;
}

/** What the block keeps once the snapshot with `standings` came: a lane
 * that has done one lap more has the sectors of that lap from the splits
 * seen of it, if it was timed whole; one that stays on its lap keeps the
 * lap before; any other starts afresh. Lanes without a lap under way are
 * forgotten. */
export function followSectors(
  seen: Readonly<Record<number, SeenSectors>>,
  standings: readonly Standing[],
): Record<number, SeenSectors> {
  const next: Record<number, SeenSectors> = {};
  for (const standing of standings) {
    const clock = standing.lap_clock;
    if (!clock) continue;
    const before = seen[standing.lane];
    let last: Times = [];
    if (before && standing.laps === before.laps) last = before.last;
    else if (before && standing.laps === before.laps + 1 && clock.last_whole) {
      last = sectorTimes(before.splits, standing.last_lap_ms);
    }
    next[standing.lane] = { laps: standing.laps, splits: clock.splits_ms, last };
  }
  return next;
}

/** How a sector time compares. */
export type SectorMark = 'fastest' | 'personal' | null;

/** A cell of a line: a time, whether it is of the lap before, its mark. */
export interface SectorCell {
  ms: number | null;
  before: boolean;
  mark: SectorMark;
}

/** A lane's line, and the sectors of its best lap. */
export interface SectorRow {
  lane: number;
  cells: SectorCell[];
  best: SectorCell[];
}

/** The lines of the lanes shown (in the order of `standings`, the race's)
 * with as many sectors as any of them has; `count` 0 before the first
 * sector time. */
export function sectorRows(
  standings: readonly Standing[],
  lanes: readonly number[],
  seen: Readonly<Record<number, SeenSectors>>,
): { count: number; rows: SectorRow[] } {
  const shown = standings.filter((standing) => lanes.includes(standing.lane));
  const count = Math.max(
    0,
    ...shown.map((standing) => {
      const splits = standing.lap_clock?.splits_ms.length ?? 0;
      return Math.max(
        splits === 0 ? 0 : splits + 1,
        standing.best_sectors_ms?.length ?? 0,
        seen[standing.lane]?.last.length ?? 0,
      );
    }),
  );
  // The best of each sector among the best laps of every lane; none (no
  // mark) before any.
  const fastest = Array.from({ length: count }, (_, sector) =>
    Math.min(
      ...standings.flatMap((standing) => {
        const ms = standing.best_sectors_ms?.[sector] ?? null;
        return ms === null ? [] : [ms];
      }),
    ),
  );
  const rows = shown.map((standing): SectorRow => {
    const own = standing.best_sectors_ms ?? [];
    const current = sectorTimes(standing.lap_clock?.splits_ms ?? []);
    const last = seen[standing.lane]?.last ?? [];
    const cellOf = (ms: number | null, sector: number, before: boolean): SectorCell => {
      const best = own[sector] ?? null;
      const markOf: SectorMark =
        ms === null
          ? null
          : Number.isFinite(fastest[sector]) && ms <= fastest[sector]
            ? 'fastest'
            : best !== null && ms <= best
              ? 'personal'
              : null;
      return { ms, before, mark: markOf };
    };
    return {
      lane: standing.lane,
      cells: Array.from({ length: count }, (_, sector) => {
        const now = current[sector] ?? null;
        return now !== null
          ? cellOf(now, sector, false)
          : cellOf(last[sector] ?? null, sector, true);
      }),
      best: Array.from({ length: count }, (_, sector) => {
        const ms = own[sector] ?? null;
        return { ms, before: false, mark: ms !== null && ms <= fastest[sector] ? 'fastest' : null };
      }),
    };
  });
  return { count, rows };
}
