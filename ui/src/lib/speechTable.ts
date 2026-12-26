// The table of who speaks the announcements, as administrators edit it:
// entries in the order they are preferred, each Piper, eSpeak NG or the
// display's browser, for one language or all. What the service would
// refuse, how each entry does and what is wrong with the table as a whole.
// The rules are those of `speech_entries.rs` in the service's store.

import { voicesFor, type SpeechSettingsReply, type Voice } from './api';
import type { Schemas } from './api/schemas';
import { languages } from './i18n';
import { limits } from './limits';

export type SpeechEntry = Schemas['SpeechEntry'];
export type SpeechKind = Schemas['SpeechKind'];

/** The kinds of entry, in the order a new installation prefers them. */
export const speechKinds = [
  'piper',
  'espeak-ng',
  'browser',
] as const satisfies readonly SpeechKind[];

/** How long an entry may take before the next one speaks, in seconds. */
export const FALLBACK_SECONDS = {
  min: limits.speech_fallback_s_min,
  max: limits.speech_fallback_s_max,
} as const;

/** An entry as its form edits it. */
export interface EntryDraft {
  kind: SpeechKind;
  /** `null`: every language it can. */
  language: string | null;
  /** The id of the Piper voice; `null` for the first one of the language
   * and for the other kinds. */
  voice: string | null;
}

/** Why the service refuses a table, in the order it checks. */
export type EntriesProblem =
  | 'too_many'
  | 'id'
  | 'id_twice'
  | 'language'
  | 'voice_without_language'
  | 'entry_twice'
  | 'fallback_after';

/** Why the form does not take an entry. */
export type DraftProblem = Exclude<EntriesProblem, 'id' | 'id_twice' | 'fallback_after'>;

const isLanguage = (code: string) => /^[a-z]{2,3}$/.test(code);

const isEntryId = (id: string) =>
  /^[a-z0-9-]+$/.test(id) && id.length <= limits.speech_entry_id_chars;

/** What the form shows of `entry`. */
export function draftOf(entry: SpeechEntry): EntryDraft {
  const voice = entry.kind === 'piper' ? entry.voice : null;
  return { kind: entry.kind, language: entry.language, voice };
}

/** `draft` for another `kind`; only Piper has voices to choose from. */
export function withKind(draft: EntryDraft, kind: SpeechKind): EntryDraft {
  return { ...draft, kind, voice: kind === 'piper' ? draft.voice : null };
}

/** `draft` for another `language`, with the voice left to the default: the
 * one chosen speaks only the language before. */
export function withLanguage(draft: EntryDraft, language: string | null): EntryDraft {
  return language === draft.language ? draft : { ...draft, language, voice: null };
}

/** Whether two entries are the same one twice: of the same kind, language
 * and voice. */
function isSame(a: EntryDraft, b: EntryDraft): boolean {
  return a.kind === b.kind && a.language === b.language && a.voice === b.voice;
}

/** What is wrong with the language and voice of `draft` itself. */
function malformed(draft: EntryDraft): 'language' | 'voice_without_language' | null {
  if (draft.language !== null) return isLanguage(draft.language) ? null : 'language';
  return draft.kind === 'piper' && draft.voice !== null ? 'voice_without_language' : null;
}

/** Why the service would refuse the table, or `null`. An empty table is
 * fine. Whether the voices exist is not checked here. */
export function entriesProblem(
  entries: readonly SpeechEntry[],
  fallbackAfterS: number | null,
): EntriesProblem | null {
  if (entries.length > limits.speech_entries) return 'too_many';
  const drafts = entries.map(draftOf);
  for (const [index, entry] of entries.entries()) {
    if (!isEntryId(entry.id)) return 'id';
    if (entries.slice(0, index).some((other) => other.id === entry.id)) return 'id_twice';
    const problem = malformed(drafts[index]);
    if (problem !== null) return problem;
    if (drafts.slice(0, index).some((other) => isSame(other, drafts[index]))) return 'entry_twice';
  }
  return fallbackValid(fallbackAfterS) ? null : 'fallback_after';
}

/** Whether the service takes `seconds` as the time an entry may take. */
export function fallbackValid(seconds: number | null): seconds is number {
  return (
    seconds !== null &&
    Number.isInteger(seconds) &&
    seconds >= FALLBACK_SECONDS.min &&
    seconds <= FALLBACK_SECONDS.max
  );
}

/** Why `draft` cannot take the place of the entry `id`, or be added
 * (`id` `null`), or `null` if it can. */
export function draftProblem(
  entries: readonly SpeechEntry[],
  draft: EntryDraft,
  id: string | null,
): DraftProblem | null {
  if (id === null && entries.length >= limits.speech_entries) return 'too_many';
  const problem = malformed(draft);
  if (problem !== null) return problem;
  const others = entries.filter((entry) => entry.id !== id);
  return others.some((other) => isSame(draftOf(other), draft)) ? 'entry_twice' : null;
}

/** An id for a new entry of `kind` that no entry has: `piper`, then
 * `piper-2` and so on. */
export function newEntryId(entries: readonly SpeechEntry[], kind: SpeechKind): string {
  const taken = new Set(entries.map((entry) => entry.id));
  let id: string = kind;
  for (let number = 2; taken.has(id); number += 1) id = `${kind}-${number}`;
  return id;
}

function entryOf(id: string, on: boolean, { kind, language, voice }: EntryDraft): SpeechEntry {
  return kind === 'piper' ? { id, on, language, kind, voice } : { id, on, language, kind };
}

/** `entries` with `draft` as the last one, on. */
export function addEntry(entries: readonly SpeechEntry[], draft: EntryDraft): SpeechEntry[] {
  return [...entries, entryOf(newEntryId(entries, draft.kind), true, draft)];
}

/** `entries` with the entry `id` as `draft` says; it keeps its id, its
 * place and whether it is on. */
export function changeEntry(
  entries: readonly SpeechEntry[],
  id: string,
  draft: EntryDraft,
): SpeechEntry[] {
  return entries.map((entry) => (entry.id === id ? entryOf(id, entry.on, draft) : entry));
}

/** The installed Piper voices that speak `language`, the default first. */
export function piperVoices(voices: Voice[], language: string): Voice[] {
  return voicesFor(voices, language).filter((voice) => voice.engine === 'piper');
}

const covers = (entry: SpeechEntry, language: string) =>
  entry.language === null || entry.language === language;

/** The voice of the service that speaks for `entry` in `language`, as the
 * service finds it; `null` if none can, or the browser speaks. A missing
 * voice is not replaced by another. */
export function entryVoice(entry: SpeechEntry, language: string, voices: Voice[]): Voice | null {
  if (!covers(entry, language) || entry.kind === 'browser') return null;
  if (entry.kind === 'piper') {
    const own = piperVoices(voices, language);
    return own.find((voice) => entry.voice === null || voice.id === entry.voice) ?? null;
  }
  return voicesFor(voices, language).find((voice) => voice.engine === entry.kind) ?? null;
}

/** The place (from 1) of the first entry of the table `entries` before
 * `entry` that is on and speaks `language` with the very same voice; `null`
 * if there is none. Displays skip `entry` in that language, as it would only
 * fail once more. */
export function sameVoiceAt(
  entry: SpeechEntry,
  entries: readonly SpeechEntry[],
  language: string,
  voices: Voice[],
): number | null {
  const voice = entryVoice(entry, language, voices);
  if (voice === null) return null;
  const own = entries.findIndex((other) => other.id === entry.id);
  const index = entries
    .slice(0, Math.max(own, 0))
    .findIndex((other) => other.on && entryVoice(other, language, voices)?.id === voice.id);
  return index === -1 ? null : index + 1;
}

/** The languages of the displays that `entry` of the table `entries` has a
 * voice of its own for, as the status tells them (`speaks`); `null` for the
 * browser. */
export function speaksOf(
  entry: SpeechEntry,
  entries: readonly SpeechEntry[],
  voices: Voice[],
): string[] | null {
  if (entry.kind === 'browser') return null;
  return languages.filter(
    (language) =>
      entryVoice(entry, language, voices) !== null &&
      sameVoiceAt(entry, entries, language, voices) === null,
  );
}

/** What a new entry begins as in its form: Piper in the UI's `language`,
 * else the first the table does not have yet. */
export function newDraft(entries: readonly SpeechEntry[], language: string): EntryDraft {
  const drafts = [language, null, ...languages].flatMap((language) =>
    speechKinds.map((kind): EntryDraft => ({ kind, language, voice: null })),
  );
  return drafts.find((draft) => draftProblem(entries, draft, null) === null) ?? drafts[0];
}

/** The places (from 1) of the entries that name the Piper voice `id`. */
export function placesOfVoice(entries: readonly SpeechEntry[], id: string): number[] {
  return entries.flatMap((entry, index) => (draftOf(entry).voice === id ? [index + 1] : []));
}

/** The voice of the first entry of the service that is on and speaks
 * `language`; `null` if none does. */
export function serviceVoice(
  entries: readonly SpeechEntry[],
  language: string,
  voices: Voice[],
): Voice | null {
  for (const entry of entries) {
    const voice = entry.on ? entryVoice(entry, language, voices) : null;
    if (voice !== null) return voice;
  }
  return null;
}

/** The Piper voice that speaks `language`: that of its first entry, else
 * the first one installed. */
export function piperVoice(
  entries: readonly SpeechEntry[],
  language: string,
  voices: Voice[],
): Voice | null {
  const own = entries.filter((entry) => entry.kind === 'piper');
  return serviceVoice(own, language, voices) ?? piperVoices(voices, language)[0] ?? null;
}

/** How to try `entry` out: the language to speak, that of the UI
 * (`language`) if the entry can, and the voice of the service, `null` for
 * the browser. `null` if it cannot speak now. */
export function trialOf(
  entry: SpeechEntry,
  language: string,
  voices: Voice[],
  browserSpeaks: boolean,
): { language: string; voice: Voice | null } | null {
  if (entry.kind === 'browser') {
    return browserSpeaks ? { language: entry.language ?? language, voice: null } : null;
  }
  const wanted = entry.language === null ? [language, ...languages] : [entry.language];
  for (const language of wanted) {
    const voice = entryVoice(entry, language, voices);
    if (voice !== null) return { language, voice };
  }
  return null;
}

/** An entry the service skips in a language after errors, for so many more
 * seconds. */
export type PausedEntry = Schemas['PausedSpeechEntry'];

/** What the service says of the engines and voices. */
export interface SpeechInstalled {
  engines: SpeechSettingsReply['engines'];
  voices: Voice[];
}

/** How an entry does, whether it is on or not. */
export type EntryStatus =
  | { kind: 'ready' }
  /** Piper for every language, with voices for some of them. */
  | { kind: 'partly'; ready: string[]; missing: string[] }
  /** An entry before it, at `place`, speaks some or all of its languages
   * with the same voice, so it is skipped there. */
  | {
      kind: 'same_voice';
      same: { language: string; place: number }[];
      ready: string[];
      missing: string[];
    }
  /** The program was not found. */
  | { kind: 'no_engine' }
  /** The voice chosen is not installed (any more). */
  | { kind: 'voice_missing'; voice: string }
  /** There is no voice for its language, or for any. */
  | { kind: 'no_voice' }
  /** Skipped after errors, by language. */
  | { kind: 'paused'; pauses: { language: string; seconds: number }[] }
  /** Only the display knows. */
  | { kind: 'display' };

const engineFound = (kind: SpeechKind, engines: SpeechInstalled['engines']) =>
  kind === 'browser' || (kind === 'piper' ? engines.piper : engines.espeak);

/** How `entry` of the table `entries` does, saved or not. An entry for every
 * language is judged by the languages a display can have. `paused` is what
 * the service says of the entries `saved`, so it does not hold for one
 * changed since. */
export function entryStatus(
  entry: SpeechEntry,
  entries: readonly SpeechEntry[],
  { engines, voices }: SpeechInstalled,
  paused: readonly PausedEntry[],
  saved: readonly SpeechEntry[],
): EntryStatus {
  if (entry.kind === 'browser') return { kind: 'display' };
  if (!engineFound(entry.kind, engines)) return { kind: 'no_engine' };
  const speaks = (language: string) => entryVoice(entry, language, voices) !== null;
  const wanted: readonly string[] = entry.language === null ? languages : [entry.language];
  const ready = wanted.filter(speaks);
  const missing = wanted.filter((language) => !speaks(language));
  if (ready.length === 0) {
    return entry.kind === 'piper' && entry.voice !== null
      ? { kind: 'voice_missing', voice: entry.voice }
      : { kind: 'no_voice' };
  }
  const same = ready.flatMap((language) => {
    const place = sameVoiceAt(entry, entries, language, voices);
    return place === null ? [] : [{ language, place }];
  });
  const asSaved = saved.some(
    (other) => other.id === entry.id && isSame(draftOf(other), draftOf(entry)),
  );
  const pauses = paused
    .filter((pause) => asSaved && pause.entry === entry.id && speaks(pause.language))
    .filter(({ language }) => sameVoiceAt(entry, entries, language, voices) === null)
    .map(({ language, seconds }) => ({ language, seconds }));
  if (pauses.length > 0) return { kind: 'paused', pauses };
  if (same.length > 0) {
    const own = ready.filter((language) => !same.some((other) => other.language === language));
    return { kind: 'same_voice', same, ready: own, missing };
  }
  return missing.length > 0 ? { kind: 'partly', ready, missing } : { kind: 'ready' };
}

/** What is wrong with the table as a whole. */
export type TableWarning =
  /** Nobody speaks. */
  | { kind: 'empty' }
  | { kind: 'all_off' }
  /** An entry wants Piper, which was not found. */
  | { kind: 'no_piper' }
  /** No voice of the service for a language of the displays: only their
   * browser speaks it, or nobody. */
  | { kind: 'only_browser'; language: string }
  | { kind: 'nobody'; language: string };

/** What to warn of in the table, while announcements are spoken at all. A
 * table with only the browser on is meant so: no warning that only the
 * browser speaks. Pauses pass by themselves and do not count. */
export function tableWarnings(
  entries: readonly SpeechEntry[],
  { engines, voices }: SpeechInstalled,
): TableWarning[] {
  if (entries.length === 0) return [{ kind: 'empty' }];
  const on = entries.filter((entry) => entry.on);
  if (on.length === 0) return [{ kind: 'all_off' }];
  const warnings: TableWarning[] = [];
  if (!engines.piper && on.some((entry) => entry.kind === 'piper')) {
    warnings.push({ kind: 'no_piper' });
  }
  const browserMeant = on.every((entry) => entry.kind === 'browser');
  for (const language of languages) {
    const service = on.some(
      (entry) => engineFound(entry.kind, engines) && entryVoice(entry, language, voices) !== null,
    );
    if (service) continue;
    const browser = on.some((entry) => entry.kind === 'browser' && covers(entry, language));
    if (!browser) warnings.push({ kind: 'nobody', language });
    else if (!browserMeant) warnings.push({ kind: 'only_browser', language });
  }
  return warnings;
}
