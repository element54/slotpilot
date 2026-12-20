// Race series: their rounds, points schemes and imports.

import { EveningsApi } from './evenings';
import type { RaceResult } from './results';
import type { Schemas } from './schemas';

/** Race series: rules, rounds, the table worked out from the results
 * assigned, points schemes, and importing a result of another
 * installation. */
export type Series = Schemas['Series'];
export type SeriesInput = Schemas['SeriesInput'];
export type SeriesKind = Schemas['SeriesKind'];
export type TieBreak = Schemas['TieBreak'];
export type SeriesRound = Schemas['SeriesRound'];
export type SeriesRoundInput = Schemas['SeriesRoundInput'];
export type SeriesDetail = Schemas['SeriesDetail'];
export type SeriesTable = Schemas['SeriesTable'];
export type SeriesRow = Schemas['SeriesRow'];
export type SeriesCell = Schemas['SeriesCell'];
export type SeriesResult = Schemas['SeriesResult'];
export type SeriesChoice = Schemas['SeriesChoice'];
export type PointsScheme = Schemas['PointsScheme'];
export type PointsSchemes = Schemas['PointsSchemes'];
export type SchemeTemplate = Schemas['SchemeTemplate'];
export type RoundSlot = Schemas['RoundSlot'];
export type ImportPreview = Schemas['ImportPreview'];
export type ImportDriver = Schemas['ImportDriver'];
export type ImportDriverChoice = Schemas['ImportDriverChoice'];
export type SeriesImported = Schemas['SeriesImported'];

/** Where a series' table downloads as JSON or CSV; needs no login. */
export function seriesExportUrl(id: number, format: 'json' | 'csv'): string {
  return `/api/series/${id}/export.${format}`;
}

export class SeriesApi extends EveningsApi {
  /** Every series with its rounds, open ones first; needs no login. */
  seriesList(): Promise<Series[]> {
    return this.request('GET', '/api/series');
  }

  /** A series with its table; needs no login. */
  series(id: number): Promise<SeriesDetail> {
    return this.request('GET', `/api/series/${id}`);
  }

  createSeries(input: SeriesInput): Promise<Series> {
    return this.request('POST', '/api/series', input);
  }

  updateSeries(id: number, input: SeriesInput): Promise<Series> {
    return this.request('PUT', `/api/series/${id}`, input);
  }

  deleteSeries(id: number): Promise<void> {
    return this.request('DELETE', `/api/series/${id}`);
  }

  /** Closes a series (read only) or opens it again. */
  closeSeries(id: number, closed: boolean): Promise<Series> {
    return this.request('PUT', `/api/series/${id}/closed`, {
      closed,
    } satisfies Schemas['SeriesClosedBody']);
  }

  addSeriesRound(id: number, round: SeriesRoundInput): Promise<Series> {
    return this.request('POST', `/api/series/${id}/rounds`, round);
  }

  updateSeriesRound(id: number, round: number, input: SeriesRoundInput): Promise<Series> {
    return this.request('PUT', `/api/series/${id}/rounds/${round}`, input);
  }

  deleteSeriesRound(id: number, round: number): Promise<Series> {
    return this.request('DELETE', `/api/series/${id}/rounds/${round}`);
  }

  /** Assigns saved result `result` to a round (`null`: the first without a
   * race, else a new one). */
  assignToSeries(id: number, result: number, round: number | null): Promise<Series> {
    return this.request('POST', `/api/series/${id}/assign`, {
      result,
      round,
    } satisfies Schemas['SeriesAssignBody']);
  }

  unassignFromSeries(id: number, result: number): Promise<Series> {
    return this.request('POST', `/api/series/${id}/unassign`, {
      result,
    } satisfies Schemas['SeriesUnassignBody']);
  }

  /** The points schemes built in and saved; needs no login. */
  pointsSchemes(): Promise<PointsSchemes> {
    return this.request('GET', '/api/series/schemes');
  }

  createPointsScheme(name: string, scheme: PointsScheme): Promise<SchemeTemplate> {
    return this.request('POST', '/api/series/schemes', {
      name,
      scheme,
    } satisfies Schemas['PointsSchemeBody']);
  }

  deletePointsScheme(id: number): Promise<void> {
    return this.request('DELETE', `/api/series/schemes/${id}`);
  }

  /** The series and round results saved from now on go to (`null`: none). */
  chooseSeries(choice: SeriesChoice | null): Promise<void> {
    return this.request('PUT', '/api/series/choice', {
      choice,
    } satisfies Schemas['SeriesChoiceBody']);
  }

  /** What a result file of another installation holds, and who its
   * drivers are here. */
  previewSeriesImport(id: number, file: unknown): Promise<ImportPreview> {
    return this.request('POST', `/api/series/${id}/import/preview`, file);
  }

  importIntoSeries(
    id: number,
    file: unknown,
    drivers: ImportDriverChoice[],
    round: number | null,
  ): Promise<SeriesImported> {
    return this.request('POST', `/api/series/${id}/import`, {
      file: file as RaceResult,
      drivers,
      round,
    } satisfies Schemas['SeriesImportBody']);
  }
}
