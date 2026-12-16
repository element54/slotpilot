import { describe, expect, it } from 'vitest';
import { deleteChoice, deleteQuestion } from './deleteQuestion';
import { translate, type Language, type MessageKey, type Params } from './i18n';

const translator = (language: Language) => (key: MessageKey, params?: Params) =>
  translate(language, key, params);

describe('deleteQuestion', () => {
  const de = translator('de');
  const en = translator('en');

  it('asks in one wording with the name quoted', () => {
    expect(deleteQuestion(de, 'Anna').text).toBe('„Anna“ löschen?');
    expect(deleteQuestion(en, 'Anna').text).toBe('Delete “Anna”?');
  });

  it('says what follows below the question, where given', () => {
    expect(deleteQuestion(de, 'Anna').detail).toBeUndefined();
    expect(deleteQuestion(de, 'Sommer', 'Die Ergebnisse bleiben.').detail).toBe(
      'Die Ergebnisse bleiben.',
    );
  });

  it('confirms with a red Delete button', () => {
    expect(deleteQuestion(de, 'Anna')).toMatchObject({ confirm: 'Löschen', danger: true });
    expect(deleteChoice(en)).toEqual({ confirm: 'Delete', danger: true });
  });
});
