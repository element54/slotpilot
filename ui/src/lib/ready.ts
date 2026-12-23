// The ready buttons as the UI shows them: before a race, and before each
// heat of a race in heats, the lanes with a driver and a ready button say
// that they are ready to start (the snapshot's `ready`).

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
