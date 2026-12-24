// Types of the lap log: every lap driven on the track, for race control.

import type { Schemas } from './schemas';

/** A lap; what is not known of it is `null`. */
export type LoggedLap = Schemas['LoggedLap'];
export type LapKind = Schemas['LapKind'];
export type LapState = Schemas['LapState'];
export type LapOrigin = Schemas['LapOrigin'];

/** Laps, newest first; `older` is where the next page begins, `null` on
 * the last. */
export type LapsPage = Schemas['LapsPage'];

export type LapTotals = Schemas['LapTotals'];

/** The totals of the laps asked for, those deleted apart. */
export type LapsSummary = Schemas['LapsSummary'];

/** A track or race profile, by the name it had then. */
export type LapProfile = Schemas['LapProfile'];

/** The passes on a track lane that did not count. */
export type LanePasses = Schemas['LanePasses'];
export type LaneHint = Schemas['LaneHint'];

/** What deleting a period takes from the lap log, or took. */
export type LapsDeleted = Schemas['LapsDeleted'];

/** Which laps: those that fit everything given. The times are instants in
 * UTC. */
export interface LapRange {
  from?: string;
  to?: string;
  track?: string;
  lane?: number;
  /** A driver's id, or `unknown`: laps nobody is known to have driven. */
  driver?: string;
  car?: number;
  kind?: LapKind;
  state?: LapState;
  origin?: LapOrigin;
}

/** A period to delete. */
export interface LapPeriod {
  from: string;
  to: string;
}

/** `values` as the query of an address, without what is not given. */
export function lapQuery(values: LapRange & { before?: string }): string {
  const query = new URLSearchParams();
  for (const [name, value] of Object.entries(values)) {
    if (value !== undefined) query.set(name, String(value));
  }
  const text = query.toString();
  return text === '' ? '' : `?${text}`;
}

/** Where the laps of `range` download as CSV. */
export function lapsExportUrl(range: LapRange): string {
  return `/api/laps/export.csv${lapQuery(range)}`;
}
