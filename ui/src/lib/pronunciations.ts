// The words Piper pronounces otherwise, as the speech settings page edits
// them: a row per word instead of the service's map by language, since a
// row may be empty or given twice while it is typed.

import { limits } from './limits';
import type { SpeechChoice } from './api';

/** A word or phrase of `language` and how to write it for Piper. */
export interface WordRow {
  /** Tells the rows apart while they are edited. */
  id: number;
  language: string;
  word: string;
  spoken: string;
}

type Pronunciations = SpeechChoice['pronunciations'];

/** The longest word and pronunciation, as `MAX_WORD_CHARS` in the
 * service's `speech_settings_api.rs`. */
export const MAX_WORD_CHARS = limits.pronunciation_chars;

/** The rows of `pronunciations`, by language and word. */
export function wordRows(pronunciations: Pronunciations): WordRow[] {
  return Object.entries(pronunciations)
    .flatMap(([language, words]) =>
      Object.entries(words).map(([word, spoken]) => ({ language, word, spoken })),
    )
    .sort((a, b) => a.language.localeCompare(b.language) || a.word.localeCompare(b.word))
    .map((row, id) => ({ id, ...row }));
}

/** `rows` with an empty one for `language` at the end. */
export function withNewRow(rows: readonly WordRow[], language: string): WordRow[] {
  const id = Math.max(-1, ...rows.map((row) => row.id)) + 1;
  return [...rows, { id, language, word: '', spoken: '' }];
}

const isEmpty = (row: WordRow) => row.word.trim() === '' && row.spoken.trim() === '';

/** What keeps `row` from being saved: a half left empty, or a word its
 * language has in an earlier row, in any case. An empty row is left out. */
export function wordProblem(
  rows: readonly WordRow[],
  row: WordRow,
): 'incomplete' | 'duplicate' | null {
  if (isEmpty(row)) return null;
  if (row.word.trim() === '' || row.spoken.trim() === '') return 'incomplete';
  const key = row.word.trim().toLowerCase();
  const first = rows.find(
    (other) => other.language === row.language && other.word.trim().toLowerCase() === key,
  );
  return first?.id === row.id ? null : 'duplicate';
}

/** The rows as the service takes them. */
export function pronunciationsOf(rows: readonly WordRow[]): Pronunciations {
  const result: Pronunciations = {};
  for (const row of rows) {
    if (isEmpty(row)) continue;
    (result[row.language] ??= {})[row.word.trim()] = row.spoken.trim();
  }
  return result;
}
