// Race evenings and their templates.

import type { Schemas } from './schemas';
import { StatisticsApi } from './statistics';

/** Race evenings: templates of their sections, the evenings with where
 * each stands, and the overview worked out from their results. */
export type SectionKind = Schemas['SectionKind'];
export type EveningSectionStatus = Schemas['EveningSectionStatus'];
export type EveningTemplate = Schemas['EveningTemplate'];
export type EveningTemplateInput = Schemas['EveningTemplateInput'];
export type EveningTemplateSection = Schemas['EveningTemplateSection'];
export type Evening = Schemas['Evening'];
export type EveningSection = Schemas['EveningSection'];
export type EveningDetail = Schemas['EveningDetail'];
export type EveningOverview = Schemas['EveningOverview'];
export type EveningRow = Schemas['EveningRow'];
export type EveningCell = Schemas['EveningCell'];

/** Where an evening's overview downloads as JSON or CSV; needs no login. */
export function eveningExportUrl(id: number, format: 'json' | 'csv'): string {
  return `/api/evenings/${id}/export.${format}`;
}

export class EveningsApi extends StatisticsApi {
  /** Every race evening, the open one first; needs no login. */
  evenings(): Promise<Evening[]> {
    return this.request('GET', '/api/evenings');
  }

  /** An evening with its overview; needs no login. */
  evening(id: number): Promise<EveningDetail> {
    return this.request('GET', `/api/evenings/${id}`);
  }

  /** Begins an evening from a template (only in setup). */
  startEvening(template: number, name: string | null): Promise<Evening> {
    return this.request('POST', '/api/evenings', {
      template,
      name,
    } satisfies Schemas['EveningStart']);
  }

  skipEveningSection(id: number, section: number): Promise<Evening> {
    return this.request('POST', `/api/evenings/${id}/skip`, {
      section,
    } satisfies Schemas['EveningSectionChoice']);
  }

  repeatEveningSection(id: number, section: number): Promise<Evening> {
    return this.request('POST', `/api/evenings/${id}/repeat`, {
      section,
    } satisfies Schemas['EveningSectionChoice']);
  }

  finishEvening(id: number): Promise<Evening> {
    return this.request('POST', `/api/evenings/${id}/finish`);
  }

  deleteEvening(id: number): Promise<void> {
    return this.request('DELETE', `/api/evenings/${id}`);
  }

  /** The evening templates, by name; needs no login. */
  eveningTemplates(): Promise<EveningTemplate[]> {
    return this.request('GET', '/api/evenings/templates');
  }

  createEveningTemplate(input: EveningTemplateInput): Promise<EveningTemplate> {
    return this.request('POST', '/api/evenings/templates', input);
  }

  updateEveningTemplate(id: number, input: EveningTemplateInput): Promise<EveningTemplate> {
    return this.request('PUT', `/api/evenings/templates/${id}`, input);
  }

  deleteEveningTemplate(id: number): Promise<void> {
    return this.request('DELETE', `/api/evenings/templates/${id}`);
  }
}
