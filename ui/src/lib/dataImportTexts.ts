// The texts of the data import that are put together of several: periods,
// refusals with their reason, warnings and notes.

import {
  ApiError,
  failureText,
  type DataImportReport,
  type SourceContent,
  type SourceTrack,
} from './api';
import { formatDate, formatNumber } from './format';
import de from './i18n/de';
import { localNumber, type MessageKey, type Translate } from './i18n';

/** A period in words, `''` or `null` for an open end. */
export function periodText(
  t: Translate,
  language: string,
  from: string | null,
  to: string | null,
): string {
  const day = (date: string) => formatDate(date, language);
  if (from && to) return t('data_import.period.range', { from: day(from), to: day(to) });
  if (from) return t('data_import.period.since', { from: day(from) });
  if (to) return t('data_import.period.until', { to: day(to) });
  return t('data_import.period.all');
}

/** What the service refused, with the reason it names. */
export function importFailureText(error: unknown, t: Translate, onloginchange: () => void): string {
  if (error instanceof ApiError) {
    const { reason, file } = error.details;
    const group = { invalid_import_source: 'problem', invalid_import_choice: 'choice_problem' };
    const prefix = group[error.code as keyof typeof group];
    const key = `data_import.${prefix}.${reason}`;
    if (prefix !== undefined && key in de) return t(key as MessageKey, { file: file ?? '' });
  }
  return failureText(error, t, onloginchange);
}

/** What the reader noticed, one line each. */
export const warningTexts = (t: Translate, content: SourceContent): string[] =>
  content.warnings.map(({ what, count, place }) => {
    const text = t(`data_import.warning.${what}`, { count: localNumber(count) });
    return place === null ? text : `${place}: ${text}`;
  });

/** What the import does not take. */
export const notTakenTexts = (t: Translate, content: SourceContent): string[] =>
  content.not_taken
    .filter(({ count }) => count > 0)
    .map(({ what, count }) => t(`data_import.not_taken.${what}`, { count: localNumber(count) }));

/** What of the choice does not go in as it is. */
export const noteTexts = (t: Translate, report: DataImportReport): string[] => [
  ...new Set(
    (report.notes ?? []).map(({ what, name, count }) =>
      t(`data_import.note.${what}`, { name: name ?? '', count: localNumber(count) }),
    ),
  ),
];

/** What is known about a track, in one line. */
export function trackFacts(t: Translate, language: string, track: SourceTrack): string {
  const facts: string[] = [];
  if (track.lanes !== null) facts.push(t('data_import.tracks.facts.lanes', { count: track.lanes }));
  if (track.lap_length_mm) {
    const length = formatNumber(track.lap_length_mm / 1000, language, 2, { upTo: true });
    facts.push(t('data_import.tracks.facts.length', { length }));
  }
  if (track.min_lap_ms) {
    const seconds = formatNumber(track.min_lap_ms / 1000, language, 3, { upTo: true });
    facts.push(t('data_import.tracks.facts.min_lap', { seconds }));
  }
  facts.push(t('data_import.tracks.facts.races', { count: localNumber(track.races) }));
  facts.push(t('data_import.tracks.facts.laps', { count: localNumber(track.laps) }));
  return facts.join(' · ');
}
