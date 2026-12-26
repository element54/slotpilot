// The speech settings page: its tabs, which race events none speaks, how it
// names languages and voices and says how the entries of the speech table
// do (lib/speechTable.ts), and installing and removing Piper voices.

import type { CatalogVoice, Voice, VoiceDownload } from './api';
import { languages, type Language, type Translate } from './i18n';
import type { EntryStatus, SpeechKind, TableWarning } from './speechTable';
import { sayKinds } from './views/say';

/** The tabs of the page, in order. */
export const speechTabs = ['general', 'events', 'pronunciation', 'install', 'test'] as const;
export type SpeechTab = (typeof speechTabs)[number];

/** The languages an entry of the table may be for: those of the UI, then
 * any other that has Piper voices. */
export function voiceLanguages(voices: readonly Voice[]): string[] {
  const more = voices
    .map((voice) => voice.language)
    .filter((language): language is string => language !== null)
    .filter((language) => !(languages as readonly string[]).includes(language));
  return [...languages, ...[...new Set(more)].sort()];
}

/** A list of event kinds (muted or short) with `kind` switched, in the order
 * the events are listed. */
export function toggleKindIn(kinds: readonly string[], kind: string): string[] {
  const next = kinds.includes(kind) ? kinds.filter((k) => k !== kind) : [...kinds, kind];
  return sayKinds.filter((k) => next.includes(k));
}

/** The voices of the catalogue offered: those of the UI's languages, in
 * their order, each by id. */
export function uiCatalog(catalog: readonly CatalogVoice[]): CatalogVoice[] {
  const order = languages as readonly string[];
  return catalog
    .filter((voice) => order.includes(voice.language))
    .sort(
      (a, b) => order.indexOf(a.language) - order.indexOf(b.language) || a.id.localeCompare(b.id),
    );
}

/** How far `download` got, in whole percent. */
export function downloadPercent(download: VoiceDownload): number {
  if (download.total_bytes <= 0) return 0;
  return Math.min(100, Math.floor((download.done_bytes * 100) / download.total_bytes));
}

/** Where the download of `voice` stands: `starting` until the service says
 * so, as `download` may still be the one before. */
export function downloadStep(
  voice: string,
  download: VoiceDownload | null,
): 'starting' | VoiceDownload['state'] {
  return download?.id === voice ? download.state : 'starting';
}

/** The model (`<name>.onnx`) and its config (`<name>.onnx.json`) among the
 * chosen files; `null` unless they are exactly those two. */
export function uploadPair(files: readonly File[]): { model: File; config: File } | null {
  if (files.length !== 2) return null;
  const model = files.find((file) => file.name.endsWith('.onnx'));
  const config = files.find((file) => file.name.endsWith('.onnx.json'));
  if (model === undefined || config === undefined) return null;
  return config.name === `${model.name}.json` ? { model, config } : null;
}

/** The language of `code` as the page names it, in the language of the UI;
 * the code itself if it has no name. */
export function languageName(code: string, language: Language): string {
  return new Intl.DisplayNames(language, { type: 'language' }).of(code) ?? code;
}

/** Several languages in one sentence, e.g. "German and English". */
function languageNames(codes: readonly string[], language: Language): string {
  const names = codes.map((code) => languageName(code, language));
  return new Intl.ListFormat(language).format(names);
}

/** A voice as the page names it: a Piper voice by its id. */
export function voiceLabel(voice: Voice): string {
  return voice.engine === 'espeak-ng' ? 'eSpeak NG' : voice.id;
}

/** An entry of the speech table in a few words, e.g. "Piper, German". */
export function entryName(
  entry: { kind: SpeechKind; language: string | null },
  t: Translate,
  language: Language,
): string {
  const speaks =
    entry.language === null
      ? t('speech_settings.all_languages')
      : languageName(entry.language, language);
  return `${t(`speech_settings.kind.${entry.kind}`)}, ${speaks}`;
}

/** What to say of an entry with the voice of one before it: first the
 * languages it has a voice of its own for. */
function sameVoiceText(
  { same, ready, missing }: Extract<EntryStatus, { kind: 'same_voice' }>,
  t: Translate,
  language: Language,
): string {
  const places = [...new Set(same.map(({ place }) => place))];
  if (places.length === 1 && ready.length === 0 && missing.length === 0) {
    return t('speech_settings.status.same_voice', { place: places[0] });
  }
  const parts = places.map((place) =>
    t('speech_settings.status.same_voice_in', {
      languages: languageNames(
        same.filter((other) => other.place === place).map((other) => other.language),
        language,
      ),
      place,
    }),
  );
  if (ready.length > 0) {
    parts.unshift(
      t('speech_settings.status.ready_in', { languages: languageNames(ready, language) }),
    );
  }
  if (missing.length > 0) {
    parts.push(
      t('speech_settings.status.missing_in', { languages: languageNames(missing, language) }),
    );
  }
  return parts.join('; ');
}

/** How an entry `of` this kind does, in words. */
export function statusText(
  status: EntryStatus,
  of: { kind: SpeechKind; language: string | null },
  t: Translate,
  language: Language,
): string {
  switch (status.kind) {
    case 'partly':
      return t('speech_settings.status.partly', {
        ready: languageNames(status.ready, language),
        missing: languageNames(status.missing, language),
      });
    case 'same_voice':
      return sameVoiceText(status, t, language);
    case 'no_engine':
      return t('speech_settings.status.no_engine', {
        engine: t(`speech_settings.kind.${of.kind}`),
      });
    case 'paused':
      return status.pauses
        .map((pause) => {
          // Its time is up, and the service finds out whether it speaks.
          const key = pause.seconds > 0 ? 'paused' : 'trying';
          const { seconds } = pause;
          return of.language === null
            ? t(`speech_settings.status.${key}_in`, {
                language: languageName(pause.language, language),
                seconds,
              })
            : t(`speech_settings.status.${key}`, { seconds });
        })
        .join('; ');
    default:
      return t(`speech_settings.status.${status.kind}`);
  }
}

/** What the page says of the table as a whole: `hints` of what is fine but
 * good to know, e.g. a computer without Piper, and `warnings` where a
 * display stays silent. An empty table says so itself. */
export function tableNotes(
  found: readonly TableWarning[],
  t: Translate,
  language: Language,
): { hints: string[]; warnings: string[] } {
  const hints: string[] = [];
  const warnings: string[] = [];
  const languagesOf = (kind: 'nobody' | 'only_browser') =>
    found.flatMap((warning) => (warning.kind === kind ? [warning.language] : []));
  const nobody = languagesOf('nobody');
  const onlyBrowser = languagesOf('only_browser');
  if (found.some((warning) => warning.kind === 'all_off')) {
    warnings.push(t('speech_settings.warning.all_off'));
  }
  if (nobody.length > 0) {
    const names = languageNames(nobody, language);
    warnings.push(t('speech_settings.warning.nobody', { languages: names }));
  }
  if (found.some((warning) => warning.kind === 'no_piper')) {
    // With a language that nobody speaks, no next entry speaks it.
    const key = nobody.length > 0 ? 'no_piper_alone' : 'no_piper';
    hints.push(t(`speech_settings.warning.${key}`));
  }
  if (onlyBrowser.length > 0) {
    const names = languageNames(onlyBrowser, language);
    hints.push(t('speech_settings.warning.only_browser', { languages: names }));
  }
  return { hints, warnings };
}
