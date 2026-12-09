// The speech settings page: whether displays speak, which race events none
// speaks, and the voice of each language (a Piper model or eSpeak NG).

import { voicesFor, type SpeechChoice, type Voice } from './api'
import { languages } from './i18n'
import { serverKinds } from './views/say'

/** The tabs of the page, in order. */
export const speechTabs = ['general', 'events', 'voices'] as const
export type SpeechTab = (typeof speechTabs)[number]

/** The languages to choose a voice for: those of the UI, then any other
 * that has Piper voices. */
export function voiceLanguages(voices: readonly Voice[]): string[] {
  const more = voices
    .map((voice) => voice.language)
    .filter((language): language is string => language !== null)
    .filter((language) => !(languages as readonly string[]).includes(language))
  return [...languages, ...[...new Set(more)].sort()]
}

/** The voice that speaks `language` when none is chosen: its first Piper
 * voice, else eSpeak NG. */
export function defaultVoice(voices: Voice[], language: string): Voice | null {
  return voicesFor(voices, language)[0] ?? null
}

/** `choice` with `language` spoken by `voice`; `null`: the default. */
export function withVoice(
  choice: SpeechChoice,
  language: string,
  voice: string | null,
): SpeechChoice {
  const voices = { ...choice.voices }
  if (voice === null) delete voices[language]
  else voices[language] = voice
  return { ...choice, voices }
}

/** The voice chosen for `language` if it cannot speak it any more, e.g.
 * its model was removed; `null` if it can or none is chosen. */
export function missingVoice(
  chosen: Record<string, string>,
  voices: Voice[],
  language: string,
): string | null {
  const id = chosen[language]
  if (id === undefined) return null
  return voicesFor(voices, language).some((voice) => voice.id === id) ? null : id
}

/** `muted` with `kind` switched, in the order the events are listed. */
export function toggleMuted(muted: readonly string[], kind: string): string[] {
  const next = muted.includes(kind) ? muted.filter((k) => k !== kind) : [...muted, kind]
  return serverKinds.filter((k) => next.includes(k))
}
