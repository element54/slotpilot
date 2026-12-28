import de from './i18n/de';
import en from './i18n/en';
import type { Message } from './i18n/message';
import { formatNumber } from './format';

export const languages = ['de', 'en'] as const;
export type Language = (typeof languages)[number];
export type MessageKey = keyof typeof de;
export type Params = Record<string, string | number | LocalNumber | TextList>;

/** A number a text shows in the notation of its language (`10,000` in
 * English, `10.000` in German), such as a limit of the service; a plain
 * number parameter is shown as it is. */
export class LocalNumber {
  constructor(readonly value: number) {}
}

/** `value` as a parameter shown in the text's language, see
 * [`LocalNumber`]. */
export const localNumber = (value: number) => new LocalNumber(value);

/** Texts of the catalogue inside another text, shown in its language and
 * separated by commas. */
export class TextList {
  constructor(readonly texts: readonly { key: MessageKey; params?: Params }[]) {}
}

/** A text for people: one for every language, or one per language code
 * (`{de, en, …}`), shown in the UI's language, else in English, else in
 * any. */
export type Text = string | { [language: string]: string };

/** The text in `language`, else in English, else in any language. */
export function textIn(text: Text | undefined, language: string): string {
  if (text === undefined) return '';
  if (typeof text === 'string') return text;
  return text[language] ?? text.en ?? Object.values(text)[0] ?? '';
}

/** A name in the UI: a text of SlotPilot by its key, or a text of its own
 * (a package's), one for every language or one per language. */
export type Label = { key: MessageKey } | { text: Text };

/** `label` in `language`: the text of its key as `t` gives it, or its own
 * text in that language (`textIn`). */
export function labelText(label: Label, t: Translate, language: string): string {
  return 'key' in label ? t(label.key) : textIn(label.text, language);
}

/** Gives the text for a key in the language chosen, as `translate` does. */
export type Translate = (key: MessageKey, params?: Params) => string;

const catalogs: Record<Language, Record<MessageKey, Message>> = { de, en };

/** The text for `key` in `language`. A `count` parameter picks the plural form. */
export function translate(language: Language, key: MessageKey, params: Params = {}): string {
  const message = catalogs[language][key];
  const shown = (value: Params[string]) => {
    if (value instanceof LocalNumber) {
      return formatNumber(value.value, language, 3, { upTo: true });
    }
    if (value instanceof TextList) {
      return value.texts.map((text) => translate(language, text.key, text.params)).join(', ');
    }
    return String(value);
  };
  const count = params.count instanceof LocalNumber ? params.count.value : Number(params.count);
  const text =
    typeof message === 'string'
      ? message
      : new Intl.PluralRules(language).select(count) === 'one'
        ? message.one
        : message.other;
  return text.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? shown(params[name]) : match,
  );
}

/** The language to start with: the saved choice if supported, else the
 * first supported browser language, else English. */
export function detectLanguage(saved: string | null, browser: readonly string[]): Language {
  const supported = (code: string | null): code is Language =>
    (languages as readonly (string | null)[]).includes(code);
  if (supported(saved)) return saved;
  for (const tag of browser) {
    const code = tag.split('-')[0].toLowerCase();
    if (supported(code)) return code;
  }
  return 'en';
}
