// The block `text`: a title or a few lines of the club's own, in one of
// four sizes, aligned to a side or the middle, on the page or in a box.
// The text may be given once for every language and, where a display in
// another language should read other words, once more for that language;
// a display shows the one of its language, else the common one. Its
// placeholders are filled in by the component
// (lib/blocks/textPlaceholders.ts).

import type { FormDescription, FormValues } from '../form/described';
import { languages, type Language } from '../i18n';
import { choiceSetting, chosen, isOn, switchSetting, textOf, textSetting } from './settings';

/** The most characters of a text, as many as a layout's setting holds. */
export const TEXT_CHARS = 500;

/** The sizes, smallest first; `title` by default. */
export const textSizes = ['small', 'text', 'title', 'large'] as const;
export type TextSize = (typeof textSizes)[number];

export const textAligns = ['left', 'center', 'right'] as const;
export type TextAlign = (typeof textAligns)[number];

/** The size of each in design pixels (`--v`): `title` as large as the
 * head's logos, `text` and `small` as the lists' and the foot's. */
export const TEXT_PIXELS: Record<TextSize, number> = { small: 20, text: 32, title: 56, large: 96 };

/** The key of the text for displays in `language`. */
const keyIn = (language: Language) => `text_${language}`;

/** The settings that hold a text: the common one and one per language.
 * Each may hold placeholders (lib/blocks/textPlaceholders.ts). */
export const TEXT_KEYS: readonly string[] = ['text', ...languages.map(keyIn)];

/** The block's own settings: the text, a text per language in its place,
 * its size, its alignment and whether it stands in a box. */
export const textSettings: FormDescription = [
  textSetting('text', 'blocks.text.text', TEXT_CHARS, 'blocks.text.text_help'),
  ...languages.map((language) =>
    textSetting(keyIn(language), `blocks.text.text_${language}`, TEXT_CHARS),
  ),
  choiceSetting(
    'size',
    'blocks.text.size',
    textSizes.map((size) => [size, `blocks.text.size.${size}`] as const),
    'title',
  ),
  choiceSetting(
    'align',
    'blocks.text.align',
    textAligns.map((align) => [align, `blocks.text.align.${align}`] as const),
  ),
  switchSetting('box', 'blocks.text.box', false),
];

/** What the block shows on a display in `language`. */
export interface TextShown {
  /** The text of the display's language, else the common one; may be
   * empty. */
  text: string;
  size: TextSize;
  align: TextAlign;
  box: boolean;
}

/** The text block with the settings `options` on a display in
 * `language`. */
export function textShown(options: Readonly<FormValues>, language: Language): TextShown {
  const own = textOf(options, keyIn(language)).trim();
  return {
    text: own !== '' ? own : textOf(options, 'text').trim(),
    size: chosen(options, 'size', textSizes, 'title'),
    align: chosen(options, 'align', textAligns),
    box: isOn(options, 'box', false),
  };
}
