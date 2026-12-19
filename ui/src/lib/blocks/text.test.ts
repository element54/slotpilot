import { describe, expect, it } from 'vitest';
import { defaultValues } from '../form/described';
import { languages } from '../i18n';
import { TEXT_CHARS, TEXT_KEYS, textSettings, textShown } from './text';

describe('the block text', () => {
  it('shows a title, left, without a box, and no words unless given', () => {
    expect(textShown(defaultValues(textSettings), 'en')).toEqual({
      text: '',
      size: 'title',
      align: 'left',
      box: false,
    });
  });

  it('describes the text, one per language, its size, its alignment and the box', () => {
    expect(textSettings.map((field) => field.key)).toEqual([
      'text',
      ...languages.map((language) => `text_${language}`),
      'size',
      'align',
      'box',
    ]);
    for (const field of textSettings) {
      if (field.type === 'text') expect(field.max_length, field.key).toBe(TEXT_CHARS);
    }
  });

  it("shows the text of the display's language, else the common one", () => {
    const options = { text: 'Club night', text_de: 'Clubabend' };
    expect(textShown(options, 'de').text).toBe('Clubabend');
    expect(textShown(options, 'en').text).toBe('Club night');
    expect(textShown({ text: 'Club night', text_de: '   ' }, 'de').text).toBe('Club night');
    expect(textShown({ text: '  Finals  ' }, 'en').text).toBe('Finals');
  });

  it('takes the size, the alignment and the box given, and the default for others', () => {
    expect(textShown({ size: 'large', align: 'right', box: true }, 'en')).toMatchObject({
      size: 'large',
      align: 'right',
      box: true,
    });
    expect(textShown({ size: 'huge', align: 'middle' }, 'en')).toMatchObject({
      size: 'title',
      align: 'left',
    });
  });

  it('names the settings that hold a text, which may hold placeholders', () => {
    expect(TEXT_KEYS).toEqual(['text', ...languages.map((language) => `text_${language}`)]);
  });
});
