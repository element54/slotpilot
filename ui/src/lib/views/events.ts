// Race events in a race view: a view shows the events of its lanes and
// the events of the race as a whole.

import { laneShown } from '../lanes';
import type { Announcement } from '../protocol';

/** The lane an event is about, or `null` for an event of the whole race. */
export function eventLane(event: Announcement): number | null {
  return 'lane' in event ? event.lane : null;
}

/** Whether a view of `lanes` (`null`: all) shows `event`; one about several
 * lanes (a chaos button they share) shows with any of them. */
export function isForLanes(event: Announcement, lanes: number[] | null): boolean {
  if ('lanes' in event && event.lanes) return event.lanes.some((lane) => laneShown(lane, lanes));
  return laneShown(eventLane(event), lanes);
}

/** Whether `event` begins a new session, so that the log starts empty. */
export function startsAnew(event: Announcement): boolean {
  return event.kind === 'race_started' || event.kind === 'race_restarted';
}

/** A shown race event. */
export interface LogEntry {
  id: number;
  /** The race clock when the event came. */
  at_ms: number;
  text: string;
}

/** The log with `entries` (oldest first) added: newest first, at most `max`. */
export function appendLog(log: LogEntry[], entries: LogEntry[], max: number): LogEntry[] {
  return [...entries].reverse().concat(log).slice(0, max);
}
