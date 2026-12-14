// The speech settings page: who speaks, which race events none speaks, the
// voice of each language (a Piper model or eSpeak NG), and installing and
// removing Piper voices.

import {
  voicesFor,
  type CatalogVoice,
  type SpeechChoice,
  type Voice,
  type VoiceDownload,
} from './api';
import { languages, type Translate } from './i18n';
import { sayKinds } from './views/say';

/** The tabs of the page, in order. */
export const speechTabs = [
  'general',
  'events',
  'voices',
  'pronunciation',
  'install',
  'test',
] as const;
export type SpeechTab = (typeof speechTabs)[number];

/** The languages to choose a voice for: those of the UI, then any other
 * that has Piper voices. */
export function voiceLanguages(voices: readonly Voice[]): string[] {
  const more = voices
    .map((voice) => voice.language)
    .filter((language): language is string => language !== null)
    .filter((language) => !(languages as readonly string[]).includes(language));
  return [...languages, ...[...new Set(more)].sort()];
}

/** The voice that speaks `language` when none is chosen: its first Piper
 * voice, else eSpeak NG. */
export function defaultVoice(voices: Voice[], language: string): Voice | null {
  return voicesFor(voices, language)[0] ?? null;
}

/** `choice` with `language` spoken by `voice`; `null`: the default. */
export function withVoice(
  choice: SpeechChoice,
  language: string,
  voice: string | null,
): SpeechChoice {
  const voices = { ...choice.voices };
  if (voice === null) delete voices[language];
  else voices[language] = voice;
  return { ...choice, voices };
}

/** The voice chosen for `language` if it cannot speak it any more, e.g.
 * its model was removed; `null` if it can or none is chosen. */
export function missingVoice(
  chosen: Record<string, string>,
  voices: Voice[],
  language: string,
): string | null {
  const id = chosen[language];
  if (id === undefined) return null;
  return voicesFor(voices, language).some((voice) => voice.id === id) ? null : id;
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

/** A size in megabytes with one decimal, e.g. `63,2 MB` in German. */
export function formatSize(bytes: number, language: string): string {
  const megabytes = new Intl.NumberFormat(language, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  }).format(Math.max(bytes / 1_000_000, 0.1));
  return `${megabytes} MB`;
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

/** A language as the page names it: the languages of the UI by name,
 * others by their code. */
export function languageName(code: string, t: Translate): string {
  return code === 'de' || code === 'en' ? t(`language.${code}`) : code;
}

/** A voice as the page names it: a Piper voice by its id. */
export function voiceLabel(voice: Voice): string {
  return voice.engine === 'espeak-ng' ? 'eSpeak NG' : voice.id;
}
