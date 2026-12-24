import { describe, expect, it } from 'vitest';
import { ApiError, type DataImportReport, type SourceContent, type SourceTrack } from './api';
import {
  importFailureText,
  noteTexts,
  notTakenTexts,
  periodText,
  trackFacts,
  warningTexts,
} from './dataImportTexts';
import { translate, type MessageKey, type Params } from './i18n';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

describe('a period in words', () => {
  it('names the ends it has', () => {
    const both = periodText(t, 'en', '2020-01-02', '2021-03-04');
    expect(both).toContain('2020');
    expect(both).toContain('2021');
    expect(periodText(t, 'en', '2020-01-02', '')).toContain('2020');
    expect(periodText(t, 'en', null, '2021-03-04')).toContain('2021');
    expect(periodText(t, 'en', '', null)).toBe(t('data_import.period.all'));
  });
});

describe('a refusal', () => {
  const refused = (
    code: ConstructorParameters<typeof ApiError>[0],
    details: ConstructorParameters<typeof ApiError>[2],
  ) => importFailureText(new ApiError(code, undefined, details), t, () => {});

  it('is said by its reason', () => {
    expect(refused('invalid_import_source', { reason: 'damaged', file: 'clubdata' })).toBe(
      t('data_import.problem.damaged', { file: 'clubdata' }),
    );
  });

  it('is said without one this page does not know', () => {
    const text = refused('invalid_import_source', { reason: 'brand_new' });
    expect(text).toBe(t('api_error.invalid_import_source'));
  });
});

describe('what the reader noticed', () => {
  const content = {
    not_taken: [
      { what: 'penalties', count: 1200 },
      { what: 'fuel_profiles', count: 0 },
    ],
    warnings: [{ what: 'rows_unreadable', count: 2, place: 'races' }],
  } as unknown as SourceContent;

  it('names only what is there and is left out', () => {
    expect(notTakenTexts(t, content)).toHaveLength(1);
    expect(notTakenTexts(t, content)[0]).toMatch(/1.?200/);
  });

  it('says where a warning is from', () => {
    expect(warningTexts(t, content)[0]).toMatch(/^races: /);
  });
});

it('says each note once', () => {
  const note = { what: 'series_closed', name: 'Ann', count: 1 };
  const report = { notes: [note, note] } as unknown as DataImportReport;
  expect(noteTexts(t, report)).toHaveLength(1);
});

it('tells of a track only what is known', () => {
  const track = {
    lanes: 4,
    lap_length_mm: 12_340,
    min_lap_ms: null,
    races: 3,
    laps: 90,
  } as unknown as SourceTrack;
  const facts = trackFacts(t, 'en', track);
  expect(facts).toContain('12.34');
  expect(facts.split(' · ')).toHaveLength(4);
});
