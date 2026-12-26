// The test of the speech output on the speech settings page: typical
// announcements with sample drivers, said by the saved speech table as a
// display would, and what became of each entry of the table.

import type { SpeechSettingsReply, Voice } from './api';
import { formatNumber } from './format';
import { languages, translate, type Language, type Translate } from './i18n';
import { saidOnce } from './prepare';
import type { Announcement } from './protocol';
import { spokenText, type Clip } from './speech';
import {
  entriesFor,
  EntrySpeaker,
  type EntryMakers,
  type EntryResult,
  type EntryStep,
  type SpeechTable,
} from './speechEntries';
import { entryName, languageName, statusText } from './speechSettings';
import { entryStatus, speaksOf, type SpeechEntry, type SpeechInstalled } from './speechTable';

/** The drivers of the samples, by lane. */
const SAMPLE_DRIVERS = ['Anna', 'Max'];

/** The race events the samples say, in this order. */
const SAMPLE_EVENTS: Announcement[] = [
  { kind: 'race_started' },
  { kind: 'fastest_lap', lane: 0, time_ms: 4_321 },
  { kind: 'lap_completed', lane: 1, lap: 12, time_ms: 4_587 },
  { kind: 'lead_change', lane: 1 },
  { kind: 'fuel_low', lane: 0, percent: 10 },
  { kind: 'final_lap', lane: 1 },
  { kind: 'chaos_called', lane: null },
  { kind: 'finished', lane: 1, position: 1 },
  { kind: 'race_over', winner: 1 },
];

/** What the test says. */
export interface Sample {
  text: string;
  /** Said only once (it holds a lap time), not worth caching. */
  once: boolean;
}

/** The sample announcements as `language` says them; the events in
 * `short` in their short form. */
export function samples(language: Language, short: readonly string[] = []): Sample[] {
  const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate(language, key, params);
  return SAMPLE_EVENTS.flatMap((event) => {
    const brief = short.includes(event.kind);
    const name = (lane: number) => SAMPLE_DRIVERS[lane] ?? '';
    const text = spokenText(event, name, t, language, 'race', brief);
    return text === null ? [] : [{ text, once: saidOnce(event, brief) }];
  });
}

/** One sample to hear a voice by, in `code`; in English for a language the
 * UI does not have. */
export function trialText(code: string): string {
  const language = (languages as readonly string[]).includes(code) ? (code as Language) : 'en';
  return samples(language)[1].text;
}

/** How long an entry took, e.g. `1,2 s` in German. */
export function spokenSeconds(ms: number, language: string): string {
  return `${formatNumber(ms / 1_000, language, 1)} s`;
}

/** The saved settings as the test needs them. */
export type SavedSpeech = Pick<SpeechSettingsReply, 'speak' | 'entries' | 'fallback_after_s'>;

/** The table a display gets of the settings: the entries that are on, with
 * the languages each has one of `voices` for. */
export function displayTable(saved: SavedSpeech, voices: Voice[]): SpeechTable {
  const entries = saved.entries
    .filter((entry) => entry.on)
    .map((entry) => ({
      id: entry.id,
      kind: entry.kind,
      language: entry.language,
      speaks: speaksOf(entry, saved.entries, voices),
    }));
  return { ...saved, entries };
}

/** `sample` said by the saved table as a display just opened says it: it
 * remembers nothing of the tests before. `onstep` hears how it went with
 * each entry asked, also where nobody can speak on this display. */
export function testClip(
  saved: SavedSpeech,
  voices: Voice[],
  language: Language,
  sample: Sample,
  make: EntryMakers,
  onstep: (step: EntryStep) => void,
): Clip {
  const table = displayTable(saved, voices);
  const clip = new EntrySpeaker(make).clip({ table, language, ...sample }, onstep);
  if (clip !== null) return clip;
  return {
    play: async () => {
      for (const entry of entriesFor(table, language)) {
        onstep({ entry, result: entry.kind === 'browser' ? 'no_browser' : 'unavailable' });
      }
    },
    stop: () => {},
  };
}

/** How it went with an entry of the table:
 *
 * - an `EntryResult` of the walk through the entries;
 * - `off`, `other_language`: it was not to speak;
 * - `current`: it is being asked or speaks;
 * - `waiting`: those before it have their turn;
 * - `not_asked`: another spoke, or the test ended before it. */
export type TestResult =
  EntryResult | 'off' | 'other_language' | 'current' | 'waiting' | 'not_asked';

/** An entry of the saved table in the report of a test. */
export interface TestRow {
  entry: SpeechEntry;
  /** Its place in the table, from 1. */
  place: number;
  result: TestResult;
  /** How long the service took to answer or the browser to begin. */
  ms?: number;
}

/** How far a test is: under way, ended by itself, or stopped. */
export type TestState = 'running' | 'over' | 'stopped';

/** The report of a test in `language` after `steps`. */
export function testRows(
  entries: readonly SpeechEntry[],
  language: Language,
  steps: readonly EntryStep[],
  state: TestState,
): TestRow[] {
  // Of the first entry without a step; those after it had no turn.
  let next: TestResult =
    state === 'running' ? 'current' : state === 'stopped' ? 'stopped' : 'not_asked';
  return entries.map((entry, index) => {
    const row = { entry, place: index + 1 };
    if (!entry.on) return { ...row, result: 'off' };
    if (entry.language !== null && entry.language !== language) {
      return { ...row, result: 'other_language' };
    }
    const step = steps.find((step) => step.entry.id === entry.id);
    if (step !== undefined) return { ...row, result: step.result, ms: step.ms };
    const result = next;
    if (state === 'running') next = 'waiting';
    if (state === 'stopped') next = 'not_asked';
    return { ...row, result };
  });
}

/** How it went with the entry of `row` of the table `entries`, in words; for
 * one without a voice of its own as the table's status says it. */
export function resultText(
  { entry, result }: TestRow,
  entries: readonly SpeechEntry[],
  spoken: Language,
  installed: SpeechInstalled,
  t: Translate,
  language: Language,
): string {
  if (result === 'other_language') {
    return t('speech_test.result.other_language', {
      language: languageName(entry.language ?? spoken, language),
    });
  }
  if (result === 'unavailable') {
    const inLanguage = { ...entry, language: spoken };
    const status = entryStatus(inLanguage, entries, installed, [], []);
    // The list of voices may be older than the answer.
    if (status.kind !== 'ready') return statusText(status, inLanguage, t, language);
  }
  return t(`speech_test.result.${result}`);
}

/** How long the entry worked, in ms; `null` if it was not asked or was
 * refused at once. */
export function tookMs({ result, ms }: TestRow): number | null {
  const atOnce: readonly TestResult[] = ['unavailable', 'paused', 'busy', 'unknown'];
  return ms === undefined || atOnce.includes(result) ? null : ms;
}

/** Whether the entry spoke though it took longer than the limit, which only
 * the last one that can speak may. */
export function tookTooLong(row: TestRow, saved: SavedSpeech): boolean {
  return row.result === 'spoken' && (row.ms ?? 0) > saved.fallback_after_s * 1_000;
}

/** What a test came to, in words; `ok`: an entry spoke. */
export function conclusion(
  rows: readonly TestRow[],
  saved: SavedSpeech,
  spoken: Language,
  t: Translate,
  language: Language,
): { ok: boolean; text: string } {
  const silent = (text: string) => ({ ok: false, text });
  if (!saved.speak) return silent(t('view.voice.off'));
  const by = rows.find((row) => row.result === 'spoken');
  if (by !== undefined) {
    const entry = entryName(by.entry, t, language);
    return { ok: true, text: t('speech_test.spoke', { place: by.place, entry }) };
  }
  if (rows.every(({ result }) => result === 'off' || result === 'other_language')) {
    return silent(t('speech_test.no_entry', { language: languageName(spoken, language) }));
  }
  if (rows.some((row) => row.result === 'blocked')) return silent(t('speech_test.blocked'));
  return silent(t('speech_test.nobody'));
}
