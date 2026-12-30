// Race control's form for a penalty or a correction beside the standings:
// opened from a driver's row, it belongs to that lane, heat and run, and
// goes away with them instead of hitting whoever drives there next.

import { shownHeat } from './meeting';
import type { Snapshot } from './protocol';

export type RaceFormKind = 'penalty' | 'correction';

/** What a form was opened for. */
export interface RaceForm {
  kind: RaceFormKind;
  /** The standings row: the lane, in qualifying the participant. */
  lane: number;
  /** The heat (or run of a qualifying) on show as it was opened
   * (`shownHeat`). */
  heat: number | null;
  /** Who had the row (`rowDriver`). */
  driver: string;
}

type Run = Pick<Snapshot, 'track' | 'meeting' | 'qualifying' | 'standings' | 'elapsed_ms'>;

/** Who has standings row `lane`: its team, however its drivers change,
 * else its driver. */
function rowDriver(snapshot: Pick<Snapshot, 'track'>, lane: number): string {
  const entry = snapshot.track.lanes[lane];
  if (entry?.team) {
    const drivers = (entry.drivers ?? []).map((driver) => driver.id).sort((a, b) => a - b);
    return `team ${entry.team.id ?? ''}: ${drivers.join(', ')}`;
  }
  return entry?.driver ? `driver ${entry.driver.id}` : '';
}

/** The form of `kind` for standings row `lane` of the run on show. */
export function raceForm(kind: RaceFormKind, lane: number, snapshot: Run): RaceForm {
  return { kind, lane, heat: shownHeat(snapshot), driver: rowDriver(snapshot, lane) };
}

/** Whether the row `form` was opened for is still on show. */
export function formFits(form: RaceForm, snapshot: Run): boolean {
  return (
    snapshot.standings.some((standing) => standing.lane === form.lane) &&
    shownHeat(snapshot) === form.heat &&
    rowDriver(snapshot, form.lane) === form.driver
  );
}

/** How far a run is, to tell it from the next one (`sameRun`). */
export interface RunMark {
  elapsedMs: number;
  laps: number;
}

export function runMark(snapshot: Pick<Snapshot, 'elapsed_ms' | 'standings'>): RunMark {
  return {
    elapsedMs: snapshot.elapsed_ms,
    laps: snapshot.standings.reduce((sum, standing) => sum + standing.laps, 0),
  };
}

/** Whether `now` still belongs to the run of `before`. A restarted run has
 * its clock and its laps begin anew; the clock alone does so between heats
 * and between the drivers of a qualifying, the laps alone sink by a
 * correction. */
export function sameRun(before: RunMark, now: RunMark): boolean {
  return now.elapsedMs >= before.elapsedMs || (now.laps > 0 && now.laps >= before.laps);
}
