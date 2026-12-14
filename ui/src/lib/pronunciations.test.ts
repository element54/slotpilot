import { describe, expect, it } from 'vitest';
import { pronunciationsOf, withNewRow, wordProblem, wordRows } from './pronunciations';

const words = { en: { Pole: 'Pohl' }, de: { Pole: 'Pohl', Chaos: 'Kaos' } };

describe('the words pronounced otherwise', () => {
  it('are rows by language and word, and turn back into the list', () => {
    const rows = wordRows(words);
    expect(rows.map((row) => [row.language, row.word, row.spoken])).toEqual([
      ['de', 'Chaos', 'Kaos'],
      ['de', 'Pole', 'Pohl'],
      ['en', 'Pole', 'Pohl'],
    ]);
    expect(pronunciationsOf(rows)).toEqual(words);
  });

  it('take a new row, left out while empty', () => {
    const rows = withNewRow(wordRows(words), 'de');
    expect(new Set(rows.map((row) => row.id)).size).toBe(4);
    expect(wordProblem(rows, rows[3])).toBeNull();
    expect(pronunciationsOf(rows)).toEqual(words);
    expect(withNewRow([], 'de')[0].id).toBe(0);
  });

  it('are trimmed', () => {
    expect(pronunciationsOf([{ id: 0, language: 'de', word: ' Chaos ', spoken: 'Kaos ' }])).toEqual(
      { de: { Chaos: 'Kaos' } },
    );
  });

  it('need both halves and no word twice in a language', () => {
    const row = (id: number, language: string, word: string, spoken: string) => ({
      id,
      language,
      word,
      spoken,
    });
    const rows = [
      row(0, 'de', 'Chaos', 'Kaos'),
      row(1, 'de', 'chaos ', 'Kaoss'),
      row(2, 'en', 'Chaos', 'Kayoss'),
      row(3, 'de', 'Pole', ' '),
      row(4, 'de', '', 'Pohl'),
    ];
    expect(rows.map((r) => wordProblem(rows, r))).toEqual([
      null,
      'duplicate',
      null,
      'incomplete',
      'incomplete',
    ]);
  });
});
