// Race evenings and their templates.

import type { Schemas } from './schemas';

/** Race evenings: templates of their sections, the evenings with where
 * each stands, and the overview worked out from their results. */
export type SectionKind = Schemas['SectionKind'];
export type EveningSectionStatus = Schemas['EveningSectionStatus'];
export type EveningTemplate = Schemas['EveningTemplate'];
export type EveningTemplateInput = Schemas['EveningTemplateInput'];
export type EveningTemplateSection = Schemas['EveningTemplateSection'];
export type Evening = Schemas['RaceDay'];
export type EveningInput = Schemas['EveningInput'];
export type EveningSection = Schemas['EveningSection'];
export type EveningDetail = Schemas['EveningDetail'];
export type EveningOverview = Schemas['EveningOverview'];
export type EveningRow = Schemas['EveningRow'];
export type EveningCell = Schemas['EveningCell'];

/** Where an evening's overview downloads as JSON or CSV; needs no login. */
export function eveningExportUrl(id: number, format: 'json' | 'csv'): string {
  return `/api/evenings/${id}/export.${format}`;
}
