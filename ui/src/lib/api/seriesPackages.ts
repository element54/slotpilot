// The package of a series: what takes it from one installation to
// another. It is made for a series, or uploaded, matched with what is
// here, tried out and taken over.

import type { Schemas } from './schemas';

/** The kinds of what may be somebody or something here already. */
export type MatchKind = 'drivers' | 'cars' | 'teams';

/** A package uploaded, with what of it is not known here. */
export type SeriesPackageUpload = Schemas['SeriesPackageUpload'];
export type SeriesPackageContent = Schemas['SeriesPackageContent'];
export type SeriesPackageUnknown = Schemas['SeriesPackageUnknown'];
export type SeriesPackageCandidate = Schemas['SeriesPackageCandidate'];
export type SeriesPackageTraits = Schemas['SeriesPackageTraits'];
export type SeriesPackageChoices = Schemas['SeriesPackageChoices'];
export type SeriesPackagePreview = Schemas['SeriesPackagePreview'];
export type SeriesPackageItem = Schemas['SeriesPackageItem'];
export type SeriesPackageDifference = Schemas['SeriesPackageDifference'];
export type SeriesPackageField = Schemas['SeriesPackageField'];
export type SeriesPackageSide = Schemas['SeriesPackageSide'];
export type SeriesPackageTally = Schemas['SeriesPackageTally'];
export type SeriesPackageNote = Schemas['SeriesPackageNote'];
export type SeriesPackageImported = Schemas['SeriesPackageImported'];

export const SERIES_PACKAGES_URL = '/api/series-packages';

export const seriesPackagePath = (id: string) => `${SERIES_PACKAGES_URL}/${encodeURIComponent(id)}`;

/** Where a photo or melody of an upload is served, as the package names it
 * (`photos/….jpg`). */
export const seriesPackageFileUrl = (id: string, file: string) =>
  `${seriesPackagePath(id)}/${file.split('/').map(encodeURIComponent).join('/')}`;

/** A file to download, as the service names it. */
export interface NamedFile {
  file: Blob;
  name: string;
}

/** The file name a download comes with; `null` without one. */
export function fileNameOf(response: Response): string | null {
  const header = response.headers.get('Content-Disposition') ?? '';
  return /filename="([^"]+)"/.exec(header)?.[1] ?? null;
}
