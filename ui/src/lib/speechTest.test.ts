import { describe, expect, it } from 'vitest';
import { ApiError, type Voice } from './api';
import { translate, type MessageKey, type Params } from './i18n';
import type { EntryMakers, EntryResult, EntryStep } from './speechEntries';
import type { SpeechEntry } from './speechTable';
import {
  conclusion,
  resultText,
  samples,
  spokenSeconds,
  testClip,
  testRows,
  tookMs,
  tookTooLong,
  type SavedSpeech,
  type TestResult,
} from './speechTest';

const sampleTexts = (...args: Parameters<typeof samples>) =>
  samples(...args).map((sample) => sample.text);

describe('samples', () => {
  it('says typical announcements in the language, with sample drivers', () => {
    const de = sampleTexts('de');
    expect(de).toContain('Start!');
    expect(de).toContain('Schnellste Runde: Anna, 4,32');
    expect(de.length).toBeGreaterThanOrEqual(6);
    expect(new Set(de).size).toBe(de.length);
    const en = sampleTexts('en');
    expect(en).toHaveLength(de.length);
    expect(en).toContain('Fastest lap: Anna, 4.32');
  });

  it('says the events chosen short in their short form', () => {
    const de = sampleTexts('de', ['fastest_lap', 'finished']);
    expect(de).toContain('Anna schnellste Runde');
    expect(de).toContain('Max im Ziel');
    expect(de).toContain('Max, 4,59');
  });

  it('says once what holds a lap time, as a display does', () => {
    const once = (short: string[]) =>
      samples('de', short)
        .filter((sample) => sample.once)
        .map((sample) => sample.text);
    expect(once([])).toEqual(['Schnellste Runde: Anna, 4,32', 'Max, 4,59']);
    expect(once(['fastest_lap'])).toEqual(['Max, 4,59']);
  });
});

describe('spokenSeconds', () => {
  it('says how long the service took, in seconds', () => {
    expect(spokenSeconds(1_234, 'de')).toBe('1,2 s');
    expect(spokenSeconds(40, 'en')).toBe('0.0 s');
  });
});

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const piper: SpeechEntry = { id: 'piper', on: true, language: null, kind: 'piper', voice: null };
const espeak: SpeechEntry = { id: 'espeak-ng', on: true, language: null, kind: 'espeak-ng' };
const browser: SpeechEntry = { id: 'browser', on: true, language: null, kind: 'browser' };
const off = (entry: SpeechEntry): SpeechEntry => ({ ...entry, on: false });
const english = (entry: SpeechEntry): SpeechEntry => ({ ...entry, language: 'en' });

const saved = (...entries: SpeechEntry[]): SavedSpeech => ({
  speak: true,
  entries,
  fallback_after_s: 3,
});

const german: Voice = { id: 'de_DE-a', language: 'de', engine: 'piper' };
const every: Voice = { id: 'espeak-ng', language: null, engine: 'espeak-ng' };

/** Tests `settings` in German: who was asked, and the steps. */
async function run(
  settings: SavedSpeech,
  fails: Record<string, ApiError> = {},
  speaks = true,
  voices = [german, every],
) {
  const asked: string[] = [];
  const steps: EntryStep[] = [];
  const sound = () => ({ play: async () => 'spoken' as const, stop: () => {} });
  const make: EntryMakers = {
    service: async ({ entry, once }) => {
      asked.push(`${entry}${once ? ' once' : ''}`);
      if (fails[entry]) throw fails[entry];
      return new Blob();
    },
    sound,
    browser: speaks
      ? () => {
          asked.push('browser');
          return sound();
        }
      : null,
  };
  const sample = { text: 'Max, 4,59', once: true };
  await testClip(settings, voices, 'de', sample, make, (step) => steps.push(step)).play();
  const rows = testRows(settings.entries, 'de', steps, 'over');
  return { asked, rows, results: rows.map((row) => row.result) };
}

describe('testClip', () => {
  it('goes through the entries that are on until one speaks', async () => {
    const second = { ...piper, id: 'piper-2' };
    const last = { ...browser, id: 'browser-2' };
    const table = saved(off(browser), english(piper), second, espeak, last);
    const fails = { 'piper-2': new ApiError('speech_failed', undefined, { reason: 'timeout' }) };
    const { asked, results } = await run(table, fails);
    expect(asked).toEqual(['piper-2 once', 'espeak-ng once']);
    expect(results).toEqual(['off', 'other_language', 'timeout', 'spoken', 'not_asked']);
  });

  it('says why nobody is asked', async () => {
    expect((await run(saved(browser), {}, false)).results).toEqual(['no_browser']);
    expect((await run({ ...saved(piper), speak: false })).asked).toEqual([]);
    const { asked, results } = await run(saved(piper, browser), {}, false, []);
    expect(asked).toEqual([]);
    expect(results).toEqual(['unavailable', 'no_browser']);
  });
});

describe('testRows', () => {
  it('shows whose turn it is while the test runs', () => {
    const entries = [piper, off(espeak), browser];
    const results = (steps: EntryStep[]) =>
      testRows(entries, 'de', steps, 'running').map((row) => row.result);
    expect(results([])).toEqual(['current', 'off', 'waiting']);
    expect(results([{ entry: piper, result: 'error', ms: 20 }])).toEqual([
      'error',
      'off',
      'current',
    ]);
  });

  it('says whose turn it was when the test was stopped', () => {
    const steps: EntryStep[] = [{ entry: piper, result: 'error' }];
    const rows = testRows([piper, espeak, browser], 'de', steps, 'stopped');
    expect(rows.map((row) => row.result)).toEqual(['error', 'stopped', 'not_asked']);
  });

  it('has the places of the table and how long each took', () => {
    const steps: EntryStep[] = [{ entry: browser, result: 'spoken', ms: 40 }];
    expect(testRows([off(piper), browser], 'de', steps, 'over')).toEqual([
      { entry: off(piper), place: 1, result: 'off' },
      { entry: browser, place: 2, result: 'spoken', ms: 40 },
    ]);
  });
});

describe('resultText', () => {
  const text = (entry: SpeechEntry, result: TestResult, found = true) =>
    resultText(
      { entry, place: 1, result },
      [entry],
      'de',
      { engines: { piper: found, espeak: true }, voices: [] },
      t,
      'en',
    );

  it('says why an entry did not speak', () => {
    expect(text(piper, 'timeout')).toBe('too slow, broken off');
    expect(text(english(piper), 'other_language')).toBe('only for English');
  });

  it('says what an entry without a voice lacks', () => {
    expect(text(piper, 'unavailable')).toBe('no voice installed');
    expect(text(piper, 'unavailable', false)).toBe('Piper not found');
    expect(text({ ...piper, language: 'de', voice: 'gone' }, 'unavailable')).toBe('voice missing');
  });
});

describe('a test where two entries have the same voice', () => {
  const chosen: SpeechEntry = {
    id: 'piper-de',
    on: true,
    language: 'de',
    kind: 'piper',
    voice: german.id,
  };

  it('asks that voice once and says why not again', async () => {
    const settings = saved(chosen, piper, espeak);
    const slow = new ApiError('speech_failed', undefined, { reason: 'timeout' });
    const { asked, rows, results } = await run(settings, { 'piper-de': slow });
    expect(asked).toEqual(['piper-de once', 'espeak-ng once']);
    expect(results).toEqual(['timeout', 'unavailable', 'spoken']);
    const installed = { engines: { piper: true, espeak: true }, voices: [german, every] };
    expect(resultText(rows[1], settings.entries, 'de', installed, t, 'en')).toBe(
      'skipped: same voice as place 1',
    );
    expect(tookMs(rows[1])).toBeNull();
  });
});

describe('tookMs', () => {
  it('is only of an entry that worked', () => {
    const row = { entry: piper, place: 1 };
    expect(tookMs({ ...row, result: 'timeout', ms: 3_000 })).toBe(3_000);
    expect(tookMs({ ...row, result: 'paused', ms: 4 })).toBeNull();
    expect(tookMs({ ...row, result: 'not_asked' })).toBeNull();
  });
});

describe('tookTooLong', () => {
  it('goes by the limit of the settings', () => {
    const row = (ms: number, result: EntryResult = 'spoken') => ({
      entry: piper,
      place: 1,
      result,
      ms,
    });
    expect(tookTooLong(row(3_000), saved())).toBe(false);
    expect(tookTooLong(row(3_100), saved())).toBe(true);
    expect(tookTooLong(row(3_100), { ...saved(), fallback_after_s: 5 })).toBe(false);
    expect(tookTooLong(row(3_100, 'timeout'), saved())).toBe(false);
  });
});

describe('conclusion', () => {
  const says = async (settings: SavedSpeech, fails = {}, speaks = true) =>
    conclusion((await run(settings, fails, speaks)).rows, settings, 'de', t, 'en');

  it('names who spoke', async () => {
    expect(await says(saved(off(piper), espeak))).toEqual({
      ok: true,
      text: 'Place 2 spoke: eSpeak NG, All languages.',
    });
  });

  it('says why nobody did', async () => {
    const none = { piper: new ApiError('speech_unavailable') };
    expect((await says(saved(piper), none)).text).toBe('Nobody spoke.');
    expect((await says(saved(browser), {}, false)).text).toBe('Nobody spoke.');
    expect((await says(saved())).text).toContain('No entry is on for German');
    expect((await says(saved(off(piper), english(espeak)))).text).toContain('No entry is on');
    expect((await says({ ...saved(piper), speak: false })).text).toContain('Speech output is off');
  });
});
