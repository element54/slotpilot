import { describe, expect, it } from 'vitest';
import {
  fillTemplate,
  insertPlaceholder,
  parseTemplate,
  templateProblem,
  unknownPlaceholder,
  type Vocabulary,
} from './placeholders';

const vocabulary: Vocabulary = {
  names: { name: [], drivers: ['comma'], car: [] },
  words: ['title', 'awarded_to'],
};

describe('parseTemplate', () => {
  it('takes a text apart into lines of text, values and words', () => {
    expect(parseTemplate('{t:title}\nfor {name}, {drivers|comma}!').lines).toEqual([
      [{ kind: 'word', word: 'title' }],
      [
        { kind: 'text', text: 'for ' },
        { kind: 'value', name: 'name', format: null },
        { kind: 'text', text: ', ' },
        { kind: 'value', name: 'drivers', format: 'comma' },
        { kind: 'text', text: '!' },
      ],
    ]);
  });

  it('reads doubled braces as the braces themselves', () => {
    expect(parseTemplate('{{name}} }}').lines).toEqual([[{ kind: 'text', text: '{name} }' }]]);
  });

  it('tells a brace without its partner', () => {
    expect(parseTemplate('{name').problem).toMatch(/\{ without its \}/);
    expect(parseTemplate('name}').problem).toMatch(/\} without its \{/);
  });
});

describe('templateProblem', () => {
  it('takes what the vocabulary knows', () => {
    for (const text of ['Hello', '{name}', '{t:title}\n{drivers}\n{drivers|comma}', '{{x}}']) {
      expect(templateProblem(text, 'f', vocabulary), text).toBeNull();
    }
  });

  it('names an unknown placeholder and lists the known ones', () => {
    for (const text of [
      '{nam}',
      '{t:hello}',
      '{t}',
      '{name|comma}',
      '{drivers|}',
      '{t:title|upper}',
      '{x:y}',
      '{}',
      '{name',
    ]) {
      expect(templateProblem(text, 'f', vocabulary), text).not.toBeNull();
    }
    const problem = templateProblem('Hi {nmae}', 'fields[0].text', vocabulary);
    expect(problem).toMatch(/^fields\[0\]\.text names \{nmae\}, which is no placeholder/);
    expect(problem).toContain('{drivers|comma}');
    expect(problem).toContain('title, awarded_to');
  });
});

describe('unknownPlaceholder', () => {
  it('names the first placeholder the vocabulary does not know, as written', () => {
    expect(unknownPlaceholder('{name} {t:title}\n{drivers|comma}', vocabulary)).toBeNull();
    expect(unknownPlaceholder('Hi {nmae} {cars}', vocabulary)).toBe('{nmae}');
    expect(unknownPlaceholder('{name|upper}', vocabulary)).toBe('{name|upper}');
    expect(unknownPlaceholder('{t:hello}', vocabulary)).toBe('{t:hello}');
  });

  it('leaves a brace without its partner to the parse', () => {
    expect(unknownPlaceholder('{name', vocabulary)).toBeNull();
  });
});

describe('fillTemplate', () => {
  const values: Record<string, string> = { name: 'Night Owls', drivers: 'A · B', car: '' };
  const value = (name: string, format: string | null) =>
    format === 'comma' ? values[name].replace(' · ', ', ') : values[name];
  const word = (key: string) => `<${key}>`;

  it('fills in values and words', () => {
    expect(fillTemplate('{t:awarded_to} {name}: {drivers|comma}', value, word)).toBe(
      '<awarded_to> Night Owls: A, B',
    );
  });

  it('leaves out a line whose values are all empty', () => {
    expect(fillTemplate('{name}\n{car}\nby {car}\n{t:title}\nplain', value, word)).toBe(
      'Night Owls\n<title>\nplain',
    );
    expect(fillTemplate('{car} · {name}', value, word)).toBe(' · Night Owls');
    expect(fillTemplate('{car}', value, word)).toBe('');
  });

  it('shows a text against the rules as written', () => {
    expect(fillTemplate('{name', value, word)).toBe('{name');
  });
});

describe('insertPlaceholder', () => {
  it('puts the placeholder at the cursor', () => {
    expect(insertPlaceholder('Lap  of 20', '{lap}', { start: 4, end: 4 })).toEqual({
      text: 'Lap {lap} of 20',
      caret: 9,
    });
  });

  it('puts it in place of the selected text', () => {
    expect(insertPlaceholder('Lap X of 20', '{lap}', { start: 4, end: 5 })).toEqual({
      text: 'Lap {lap} of 20',
      caret: 9,
    });
  });

  it('takes a selection made backwards as it is', () => {
    expect(insertPlaceholder('Lap X of 20', '{lap}', { start: 5, end: 4 })).toEqual({
      text: 'Lap {lap} of 20',
      caret: 9,
    });
  });

  it('puts it at the start', () => {
    expect(insertPlaceholder(' left', '{time_left}', { start: 0, end: 0 })).toEqual({
      text: '{time_left} left',
      caret: 11,
    });
  });

  it('appends it without a cursor', () => {
    expect(insertPlaceholder('Lap ', '{lap}', null)).toEqual({ text: 'Lap {lap}', caret: 9 });
  });

  it('keeps a cursor beyond the text within it', () => {
    expect(insertPlaceholder('Lap', '{lap}', { start: 7, end: 9 })).toEqual({
      text: 'Lap{lap}',
      caret: 8,
    });
  });

  it('fills an empty text', () => {
    expect(insertPlaceholder('', '{session}', null)).toEqual({ text: '{session}', caret: 9 });
  });
});
