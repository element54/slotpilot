// The ready buttons as the UI shows them: before a race, and before each
// heat of a race in heats, the lanes with a driver and a ready button say
// that they are ready to start (the snapshot's `ready`).

import type { Translate } from './i18n';
import { laneName } from './lanes';
import { entrantName, nextHeat } from './meeting';
import type { Ready, Snapshot } from './protocol';

/** Whether lane `index` (counting from 0) is asked and ready (`ready`) or
 * asked and not ready yet (`waiting`); `null` while it is not asked. */
export type ReadyState = 'ready' | 'waiting';

export function readyState(ready: Ready | null | undefined, index: number): ReadyState | null {
  if (!ready?.lanes.includes(index)) return null;
  return ready.ready.includes(index) ? 'ready' : 'waiting';
}

/** The lanes asked that are not ready yet, counting from 0. */
export function waitingLanes(ready: Ready | null | undefined): number[] {
  return (ready?.lanes ?? []).filter((index) => !ready?.ready.includes(index));
}

/** Whether every lane asked is ready; `false` while none is asked. */
export function allReady(ready: Ready | null | undefined): boolean {
  return (ready?.lanes.length ?? 0) > 0 && waitingLanes(ready).length === 0;
}

/** The lanes that hold the start back, as the race profile starts only
 * once everyone is ready; none while it does not, or everyone is. */
export function holdingStart(snapshot: Pick<Snapshot, 'ready'>): number[] {
  return snapshot.ready?.required ? waitingLanes(snapshot.ready) : [];
}

/** A lane asked whether it is ready, as race control's list shows it. */
export interface ReadyRow {
  /** The track lane, counting from 0. */
  lane: number;
  name: string;
  /** Who drives there at the next start, a team by its name; `null` if
   * unknown. */
  driver: string | null;
  ready: boolean;
}

/** The lanes asked whether they are ready, in lane order, each with who
 * drives there at the next start: in a race in heats the next heat's
 * driver (the views may still show the heat driven last), else the lane's
 * assignment; a team by its name, as race control names team lanes. */
export function readyRows(
  snapshot: Pick<Snapshot, 'ready' | 'track' | 'meeting' | 'state'>,
  t: Translate,
): ReadyRow[] {
  const ready = snapshot.ready;
  if (!ready) return [];
  const meeting = snapshot.meeting;
  const next = meeting ? nextHeat(meeting, snapshot.state) : null;
  const heat = meeting && next !== null ? meeting.heats[next] : null;
  const driver = (lane: number): string | null => {
    if (!meeting) {
      const entry = snapshot.track.lanes[lane];
      return entry?.team?.name ?? entry?.driver?.name ?? null;
    }
    const seat = heat?.seats.find((each) => each.lane === lane);
    const entrant = meeting.entrants.find((each) => each.driver.id === seat?.driver);
    return entrant ? entrantName(entrant) : null;
  };
  return ready.lanes.map((lane) => ({
    lane,
    name: laneName(snapshot.track.lanes, lane, t),
    driver: driver(lane),
    ready: ready.ready.includes(lane),
  }));
}
