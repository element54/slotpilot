// Race series: their rounds, points schemes and imports.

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
