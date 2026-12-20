// Saved results and the run under way, with their penalties, corrections
// and certificates, the records and the laps of the ghost.

import { DisplaysApi } from './displays';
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

export class ResultsApi extends DisplaysApi {
  /** Every saved result, newest first; needs no login. */
  results(): Promise<ResultSummary[]> {
    return this.request('GET', '/api/results');
  }

  /** The lap records of every track profile, by its name; needs no login. */
  records(): Promise<TrackRecords[]> {
    return this.request('GET', '/api/records');
  }

  /** The laps to drive against on the track profile `track`; needs no
   * login. */
  ghostLaps(track: string): Promise<GhostLaps> {
    return this.request('GET', `/api/records/ghosts?track=${encodeURIComponent(track)}`);
  }

  /** One result with every lap time; needs no login. */
  result(id: number): Promise<SavedResult> {
    return this.request('GET', `/api/results/${id}`);
  }

  /** The run under way with every lap time and its race events; needs no
   * login. Fails with `no_run` in setup. */
  run(): Promise<LiveRun> {
    return this.request('GET', '/api/run');
  }

  /** Race control and administrators only. */
  deleteResult(id: number): Promise<void> {
    return this.request('DELETE', `/api/results/${id}`);
  }

  /** Names run `run` (all its results), or takes the name away with an
   * empty name or `null`; race control and administrators. */
  setRunName(run: string, name: string | null): Promise<RunName> {
    return this.request('PUT', `/api/runs/${encodeURIComponent(run)}/name`, { name });
  }

  /** Gives a penalty in saved result `id`, which is classified again; not
   * for the run race control still holds (`run_under_way`). Race control
   * and administrators only. */
  givePenalty(id: number, penalty: GivePenalty): Promise<SavedResult> {
    return this.request('POST', `/api/results/${id}/penalties`, penalty);
  }

  /** Takes penalty `penalty` of saved result `id` back. */
  revokePenalty(id: number, penalty: number): Promise<SavedResult> {
    return this.request('DELETE', `/api/results/${id}/penalties/${penalty}`);
  }

  /** Corrects the laps of an entry of saved result `id`, which is
   * classified again; not for the run race control still holds. */
  correct(id: number, correction: MakeCorrection): Promise<SavedResult> {
    return this.request('POST', `/api/results/${id}/corrections`, correction);
  }

  /** Takes correction `correction` of saved result `id` back; only the
   * latest of its entry. */
  revokeCorrection(id: number, correction: number): Promise<SavedResult> {
    return this.request('DELETE', `/api/results/${id}/corrections/${correction}`);
  }

  /** Keeps the texts of saved result `id`'s certificates with it, so a
   * reprint looks the same. Race control and administrators only. */
  setCertificate(id: number, texts: CertificateTexts): Promise<SavedResult> {
    return this.request('PUT', `/api/results/${id}/certificate`, texts);
  }

  /** Forgets the texts of saved result `id`'s certificates: they are filled
   * in from the result again. */
  forgetCertificate(id: number): Promise<SavedResult> {
    return this.request('DELETE', `/api/results/${id}/certificate`);
  }

  /** The design of certificates printed last; needs no login. */
  certificateSettings(): Promise<CertificateSettings> {
    return this.request('GET', '/api/settings/certificates');
  }

  /** Remembers the design chosen (race control and administrators): a
   * design built in by its name, or one of one's own by its id
   * (`unknown_certificate_design` if there is none,
   * `certificate_design_unusable` if it has a problem). */
  setCertificateSettings(settings: CertificateSettings): Promise<CertificateSettings> {
    return this.request('PUT', '/api/settings/certificates', settings);
  }
}
