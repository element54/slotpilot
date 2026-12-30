// Saved results and the run under way, with their penalties, corrections
// and certificates, the records and the laps of the ghost.

import type { Schemas } from './schemas';

export type ResultKind = Schemas['ResultKind'];
export type ResultProfile = Schemas['ResultProfile'];
export type ResultLength = Schemas['ResultLength'];
export type ResultHeat = Schemas['ResultHeat'];
export type ResultDriver = Schemas['ResultDriver'];

/** One row of a result; times in seconds. */
export type ResultEntry = Schemas['RaceResultEntry'];

/** What a penalty in a result takes; times in seconds. */
export type ResultPenaltyKind = Schemas['ResultPenaltyKind'];
export type ResultPenalty = Schemas['RaceResultPenalty'];

/** What a correction in a result did; laps count from 1 as the corrected
 * laps stood when it was made, times in seconds. */
export type ResultCorrectionKind = Schemas['ResultCorrectionKind'];
export type ResultCorrection = Schemas['RaceResultCorrection'];

/** A correction to make in a saved result. */
export type MakeCorrection = Schemas['MakeCorrection'];

/** A penalty to give in a saved result. */
export type GivePenalty = Schemas['GivePenalty'];

/** Something that happened during a run; times in seconds. */
export type ResultEvent = Schemas['RaceResultEvent'];

/** What became of a pass at start/finish. Counted: `started` (timing
 * starts), `lap`, `finished`, `penalty` (on an empty tank, with a penalty);
 * the others are not counted. */
export type PassStatus = NonNullable<ResultEvent['pass']>;

/** A saved result in the `slotpilot.result` format, best first. */
export type RaceResult = Schemas['RaceResult'];

/** A lap of a saved run, as the records list it; from `GET /api/records`. */
export type RecordLap = Schemas['RecordLap'];

/** The records of one track profile, each list fastest first. */
export type TrackRecords = Schemas['TrackRecords'];

/** The laps the race views' ghost drives against on a track: the track
 * record and each driver's best lap, with their sector times; from
 * `GET /api/records/ghosts`. */
export type GhostLaps = Schemas['GhostLaps'];
export type GhostLap = Schemas['GhostLap'];

/** The run under way as a result so far, from `GET /api/run`. */
export type LiveRun = Schemas['LiveRun'];

/** A result as the list shows it. */
export type ResultSummary = Schemas['ResultSummary'];
export type SavedResult = Schemas['SavedResult'];
/** What became of the overall result when one of its heats was changed. */
export type OverallAfterChange = Schemas['OverallAfterChange'];
export type RunName = Schemas['RunName'];
/** How evenly an entry of a saved result lapped, in the order of its
 * entries. */
export type EntryConsistency = Schemas['EntryConsistency'];

/** The texts on a result's certificates: event, place, date and the line
 * under the signature. */
export type CertificateTexts = Schemas['CertificateTexts'];

/** How certificates are printed: the design chosen last, the name of a
 * design built into the UI or the id of a design of one's own. Read, it
 * is the design that applies: `classic` for a design of one's own that is
 * gone or has a problem. */
export type CertificateSettings = Schemas['CertificateSettings'];

/** Where a result downloads as a file. */
export function resultExportUrl(id: number, format: 'json' | 'csv'): string {
  return `/api/results/${id}/export.${format}`;
}

/** Where a saved result's event log downloads as CSV. */
export function resultEventsUrl(id: number): string {
  return `/api/results/${id}/events.csv`;
}

/** Where a saved result's sector times and top speeds download as CSV,
 * one row per lap. */
export function resultTimingUrl(id: number): string {
  return `/api/results/${id}/timing.csv`;
}
