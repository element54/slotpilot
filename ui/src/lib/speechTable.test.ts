import { describe, expect, it } from 'vitest';
import type { Voice } from './api';
import { limits } from './limits';
import {
  addEntry,
  changeEntry,
  draftOf,
  draftProblem,
  entriesProblem,
  entryStatus,
  entryVoice,
  fallbackValid,
  newDraft,
  newEntryId,
  piperVoice,
  piperVoices,
  placesOfVoice,
  serviceVoice,
  speaksOf,
  tableWarnings,
  trialOf,
  withKind,
  withLanguage,
  type EntryDraft,
  type PausedEntry,
  type SpeechEntry,
  type SpeechInstalled,
} from './speechTable';

const FALLBACK = limits.speech_fallback_s_default;

const piper = (id: string, language: string | null, voice: string | null = null): SpeechEntry => ({
  id,
  on: true,
  language,
  kind: 'piper',
  voice,
});
const espeak = (id: string, language: string | null = null): SpeechEntry => ({
  id,
  on: true,
  language,
  kind: 'espeak-ng',
});
const browser = (id = 'browser', language: string | null = null): SpeechEntry => ({
  id,
  on: true,
  language,
  kind: 'browser',
});
const off = (entry: SpeechEntry): SpeechEntry => ({ ...entry, on: false });

/** The table of a new installation. */
const table = [piper('piper', null), espeak('espeak-ng'), browser()];

const eva: Voice = { id: 'eva', language: 'de', engine: 'piper' };
const kerstin: Voice = { id: 'kerstin', language: 'de', engine: 'piper' };
const amy: Voice = { id: 'amy', language: 'en', engine: 'piper' };
const siwis: Voice = { id: 'siwis', language: 'fr', engine: 'piper' };
const ng: Voice = { id: 'espeak-ng', language: null, engine: 'espeak-ng' };

/** What is installed when these voices are; without any, no program. */
const installed = (...voices: Voice[]): SpeechInstalled => ({
  engines: {
    piper: voices.some((voice) => voice.engine === 'piper'),
    espeak: voices.includes(ng),
  },
  voices,
});

// The cases of `speech_entries.rs`.
describe('entriesProblem', () => {
  const check = (...entries: SpeechEntry[]) => entriesProblem(entries, FALLBACK);

  it('takes the table of a new installation', () => {
    expect(check(...table)).toBeNull();
  });

  it('refuses an entry twice, also if one is off', () => {
    const makes = [
      (id: string, language: string) => piper(id, language),
      (id: string, language: string) => piper(id, language, 'kerstin'),
      espeak,
      browser,
    ];
    for (const make of makes) {
      expect(check(make('one', 'de'), off(make('two', 'de')))).toBe('entry_twice');
      expect(check(make('one', 'de'), make('two', 'en'))).toBeNull();
    }
    expect(check(espeak('one'), espeak('two'))).toBe('entry_twice');
  });

  it('takes another voice or language as another entry', () => {
    expect(
      check(
        piper('one', 'de', 'kerstin'),
        piper('two', 'de', 'eva'),
        piper('three', 'de'),
        piper('four', null),
      ),
    ).toBeNull();
  });

  it('refuses an id twice', () => {
    expect(check(espeak('one'), browser('one'))).toBe('id_twice');
  });

  it('refuses a malformed entry', () => {
    const longest = 'a'.repeat(limits.speech_entry_id_chars);
    for (const id of ['piper-2', '7', longest]) expect(check(piper(id, null)), id).toBeNull();
    for (const id of ['', 'Piper', 'piper_2', 'pipér', 'piper\n', `${longest}a`]) {
      expect(check(piper(id, null)), id).toBe('id');
    }
    for (const language of ['', 'd', 'DE', 'de-DE', 'deutsch', 'de\n']) {
      expect(check(browser('a', language)), language).toBe('language');
    }
    expect(check(browser('a', 'gsw'))).toBeNull();
    expect(check(piper('a', null, 'kerstin'))).toBe('voice_without_language');
  });

  it('takes an empty table but no endless one', () => {
    const entries = Array.from({ length: limits.speech_entries + 1 }, (_, n) =>
      piper(`piper-${n}`, 'de', `voice-${n}`),
    );
    expect(check()).toBeNull();
    expect(check(...entries.slice(1))).toBeNull();
    expect(check(...entries)).toBe('too_many');
  });

  it('names the first problem, as the service does', () => {
    expect(entriesProblem([piper('A', null, 'eva')], 0)).toBe('id');
    expect(check(espeak('a', 'DE'), espeak('a'))).toBe('language');
    expect(check(espeak('a'), espeak('a'))).toBe('id_twice');
  });

  it('takes only whole seconds in range for the time an entry has', () => {
    const { speech_fallback_s_min: min, speech_fallback_s_max: max } = limits;
    for (const seconds of [min, FALLBACK, max]) {
      expect(entriesProblem([], seconds)).toBeNull();
      expect(fallbackValid(seconds)).toBe(true);
    }
    for (const seconds of [min - 1, max + 1, 1.5, NaN, null]) {
      expect(entriesProblem([], seconds)).toBe('fallback_after');
      expect(fallbackValid(seconds)).toBe(false);
    }
  });
});

describe('draftProblem', () => {
  const draft: EntryDraft = { kind: 'piper', language: null, voice: null };

  it('refuses what the table has already, but not the entry edited itself', () => {
    expect(draftProblem(table, draft, null)).toBe('entry_twice');
    expect(draftProblem(table, draft, 'piper')).toBeNull();
    expect(draftProblem(table, draft, 'browser')).toBe('entry_twice');
    expect(draftProblem([off(table[0])], draft, null)).toBe('entry_twice');
    expect(draftProblem(table, { ...draft, language: 'de' }, null)).toBeNull();
  });

  it('refuses a malformed language or a voice for every language', () => {
    expect(draftProblem([], { ...draft, language: 'de-DE' }, null)).toBe('language');
    expect(draftProblem([], { ...draft, voice: 'eva' }, null)).toBe('voice_without_language');
  });

  it('adds nothing to a full table, but still changes it', () => {
    const full = Array.from({ length: limits.speech_entries }, (_, n) =>
      piper(`piper-${n}`, 'de', `voice-${n}`),
    );
    expect(draftProblem(full, draft, null)).toBe('too_many');
    expect(draftProblem(full, draft, 'piper-0')).toBeNull();
    expect(draftProblem(full.slice(1), draft, null)).toBeNull();
  });
});

describe('the draft of an entry', () => {
  it('has the voice of Piper only', () => {
    expect(draftOf(piper('a', 'de', 'eva'))).toEqual({
      kind: 'piper',
      language: 'de',
      voice: 'eva',
    });
    expect(draftOf(espeak('a', 'de'))).toEqual({ kind: 'espeak-ng', language: 'de', voice: null });
  });

  it('drops the voice with another kind or language', () => {
    const draft = draftOf(piper('a', 'de', 'eva'));
    expect(withKind(draft, 'browser')).toEqual({ kind: 'browser', language: 'de', voice: null });
    expect(withKind(draft, 'piper')).toEqual(draft);
    expect(withLanguage(draft, null)).toEqual({ kind: 'piper', language: null, voice: null });
    expect(withLanguage(draft, 'de')).toEqual(draft);
  });
});

describe('newEntryId', () => {
  it('is the kind, numbered from the second on, and free', () => {
    expect(newEntryId([], 'espeak-ng')).toBe('espeak-ng');
    expect(newEntryId(table, 'piper')).toBe('piper-2');
    expect(newEntryId([...table, piper('piper-3', 'de')], 'piper')).toBe('piper-2');
    expect(newEntryId([...table, browser('piper-2', 'de')], 'piper')).toBe('piper-3');
  });
});

describe('addEntry', () => {
  it('puts the new entry last, on, as the service takes it', () => {
    const more = addEntry(table, { kind: 'piper', language: 'de', voice: 'eva' });
    expect(more).toEqual([...table, piper('piper-2', 'de', 'eva')]);
    expect(entriesProblem(more, FALLBACK)).toBeNull();
    expect(addEntry([], { kind: 'browser', language: null, voice: null })).toEqual([browser()]);
  });
});

describe('changeEntry', () => {
  it('keeps the id, the place and whether the entry is on', () => {
    const entries = [off(table[0]), table[1]];
    const changed = changeEntry(entries, 'piper', { kind: 'browser', language: 'en', voice: null });
    expect(changed).toEqual([off(browser('piper', 'en')), table[1]]);
    expect(entries[0]).toEqual(off(table[0]));
  });
});

describe('entryVoice', () => {
  const voices = [eva, kerstin, amy, ng];

  it('is the voice chosen, else the first of the language', () => {
    expect(entryVoice(piper('a', 'de', 'kerstin'), 'de', voices)).toBe(kerstin);
    expect(entryVoice(piper('a', null), 'de', voices)).toBe(eva);
    expect(entryVoice(espeak('a'), 'de', voices)).toBe(ng);
    expect(piperVoices(voices, 'de')).toEqual([eva, kerstin]);
  });

  it('is none in place of a missing one, for another language or the browser', () => {
    expect(entryVoice(piper('a', 'de', 'gone'), 'de', voices)).toBeNull();
    expect(entryVoice(piper('a', 'de', 'amy'), 'de', voices)).toBeNull();
    expect(entryVoice(piper('a', 'de'), 'en', voices)).toBeNull();
    expect(entryVoice(piper('a', null), 'fr', voices)).toBeNull();
    expect(entryVoice(browser(), 'de', voices)).toBeNull();
  });
});

describe('speaksOf', () => {
  it('has the languages of the displays with a voice', () => {
    const voices = [eva, siwis, ng];
    const speaks = (entry: SpeechEntry) => speaksOf(entry, [entry], voices);
    expect(speaks(piper('a', null))).toEqual(['de']);
    expect(speaks(piper('a', 'de', 'gone'))).toEqual([]);
    expect(speaks(espeak('a'))).toEqual(['de', 'en']);
    expect(speaks(browser())).toBeNull();
  });

  // The cases of `speech_voices.rs`.
  it('leaves out what an entry before it, that is on, speaks with the same voice', () => {
    const voices = [eva, kerstin, amy];
    const all = (...entries: SpeechEntry[]) =>
      entries.map((entry) => speaksOf(entry, entries, voices));
    const any = piper('any', null);
    expect(all(piper('a', 'de', 'eva'), any)).toEqual([['de'], ['en']]);
    expect(all(off(piper('a', 'de', 'eva')), any)[1]).toEqual(['de', 'en']);
    expect(all(piper('a', 'de', 'kerstin'), any)).toEqual([['de'], ['de', 'en']]);
    expect(all(any, piper('a', 'de', 'eva'))).toEqual([['de', 'en'], []]);
  });
});

describe('entryStatus', () => {
  const status = (entry: SpeechEntry, there: SpeechInstalled, paused: PausedEntry[] = []) =>
    entryStatus(entry, [entry], there, paused, [entry]);

  it('is ready with a voice for its language, or for each of the displays', () => {
    expect(status(piper('a', 'de'), installed(eva))).toEqual({ kind: 'ready' });
    expect(status(piper('a', null), installed(eva, amy))).toEqual({ kind: 'ready' });
    expect(status(piper('a', 'fr'), installed(siwis))).toEqual({ kind: 'ready' });
    expect(status(espeak('a'), installed(ng))).toEqual({ kind: 'ready' });
    expect(status(off(espeak('a')), installed(ng))).toEqual({ kind: 'ready' });
  });

  it('names the languages without a voice', () => {
    expect(status(piper('a', null), installed(eva))).toEqual({
      kind: 'partly',
      ready: ['de'],
      missing: ['en'],
    });
  });

  it('says what is missing', () => {
    const found = { engines: { piper: true, espeak: true }, voices: [eva] };
    expect(status(piper('a', 'de', 'eva'), installed(ng))).toEqual({ kind: 'no_engine' });
    expect(status(espeak('a'), installed(eva))).toEqual({ kind: 'no_engine' });
    expect(status(piper('a', 'de', 'gone'), found)).toEqual({
      kind: 'voice_missing',
      voice: 'gone',
    });
    expect(status(piper('a', 'en'), found)).toEqual({ kind: 'no_voice' });
    expect(status(piper('a', null), { ...found, voices: [] })).toEqual({ kind: 'no_voice' });
  });

  it('leaves the browser to the display', () => {
    expect(status(browser(), installed())).toEqual({ kind: 'display' });
  });

  it('is paused in the languages the service says', () => {
    const paused = [
      { entry: 'a', language: 'de', seconds: 41 },
      { entry: 'b', language: 'en', seconds: 7 },
    ];
    const there = installed(eva, amy);
    expect(status(piper('a', null), there, paused)).toEqual({
      kind: 'paused',
      pauses: [{ language: 'de', seconds: 41 }],
    });
    expect(status(piper('c', null), there, paused)).toEqual({ kind: 'ready' });
    // What is missing matters more.
    expect(status(piper('a', 'de', 'gone'), there, paused).kind).toBe('voice_missing');
  });

  it('says where an entry before it has the same voice', () => {
    const first = piper('a', 'de', 'eva');
    const any = piper('any', null);
    const entries = [browser(), first, any];
    const paused = [{ entry: 'any', language: 'de', seconds: 41 }];
    const now = (...voices: Voice[]) =>
      entryStatus(any, entries, installed(...voices), paused, entries);
    const same = [{ language: 'de', place: 2 }];
    expect(now(eva, amy)).toEqual({ kind: 'same_voice', same, ready: ['en'], missing: [] });
    expect(now(eva)).toEqual({ kind: 'same_voice', same, ready: [], missing: ['en'] });
    expect(entryStatus(first, entries, installed(eva), [], entries)).toEqual({ kind: 'ready' });
    // Without the voice chosen the entry is needed, and its pause counts.
    expect(now(kerstin, amy).kind).toBe('paused');
  });

  it('is not paused once changed, as the pause was that of the saved entry', () => {
    const paused = [{ entry: 'a', language: 'de', seconds: 41 }];
    const saved = [piper('a', 'de', 'eva')];
    const there = installed(eva, kerstin);
    const now = (entry: SpeechEntry) => entryStatus(entry, [entry], there, paused, saved).kind;
    expect(now(piper('a', 'de', 'eva'))).toBe('paused');
    expect(now(piper('a', 'de', 'kerstin'))).toBe('ready');
  });
});

describe('tableWarnings', () => {
  it('has none while the service speaks every language of the displays', () => {
    expect(tableWarnings(table, installed(eva, amy, ng))).toEqual([]);
    expect(tableWarnings(table, installed(eva, ng))).toEqual([]);
  });

  it('warns when no entry is there or on', () => {
    expect(tableWarnings([], installed(ng))).toEqual([{ kind: 'empty' }]);
    expect(tableWarnings(table.map(off), installed())).toEqual([{ kind: 'all_off' }]);
  });

  it('warns of Piper missing only if an entry that is on wants it', () => {
    expect(tableWarnings(table, installed(ng))).toEqual([{ kind: 'no_piper' }]);
    expect(tableWarnings([off(table[0]), table[1]], installed(ng))).toEqual([]);
  });

  it('names each language only the browser speaks, or nobody', () => {
    expect(tableWarnings(table, installed(eva))).toEqual([
      { kind: 'only_browser', language: 'en' },
    ]);
    expect(tableWarnings([table[0], browser('b', 'de')], installed(amy))).toEqual([
      { kind: 'only_browser', language: 'de' },
    ]);
    expect(tableWarnings([table[0], off(browser())], installed(eva))).toEqual([
      { kind: 'nobody', language: 'en' },
    ]);
  });

  it('takes the browser alone as meant', () => {
    expect(tableWarnings([browser(), off(table[0])], installed())).toEqual([]);
    expect(tableWarnings([browser('b', 'de')], installed())).toEqual([
      { kind: 'nobody', language: 'en' },
    ]);
  });
});

describe('newDraft', () => {
  it("begins with Piper in the UI's language, else with what is not there yet", () => {
    expect(newDraft(table, 'de')).toEqual({ kind: 'piper', language: 'de', voice: null });
    const german = [...table, piper('piper-2', 'de')];
    expect(newDraft(german, 'de')).toEqual({ kind: 'espeak-ng', language: 'de', voice: null });
    expect(draftProblem(german, newDraft(german, 'de'), null)).toBeNull();
  });
});

describe('placesOfVoice', () => {
  it('counts the entries that name a voice from 1', () => {
    const entries = [piper('a', 'de', 'eva'), ...table, off(piper('b', 'de', 'eva'))];
    expect(placesOfVoice(entries, 'eva')).toEqual([1, 5]);
    expect(placesOfVoice(entries, 'amy')).toEqual([]);
  });
});

describe('serviceVoice and piperVoice', () => {
  const voices = [eva, kerstin, amy, ng];

  it('is that of the first entry that is on and can speak', () => {
    const entries = [
      browser(),
      off(piper('a', 'de', 'eva')),
      piper('b', 'de', 'gone'),
      espeak('c'),
      piper('d', 'de', 'kerstin'),
    ];
    expect(serviceVoice(entries, 'de', voices)).toBe(ng);
    expect(piperVoice(entries, 'de', voices)).toBe(kerstin);
    expect(serviceVoice([browser()], 'de', voices)).toBeNull();
  });

  it('takes the first Piper voice where no entry has one', () => {
    expect(piperVoice([espeak('a')], 'de', voices)).toBe(eva);
    expect(piperVoice(table, 'fr', voices)).toBeNull();
  });
});

describe('trialOf', () => {
  it("speaks the UI's language if the entry can, else another", () => {
    expect(trialOf(table[0], 'de', [eva, amy], true)).toEqual({ language: 'de', voice: eva });
    expect(trialOf(table[0], 'de', [amy], true)).toEqual({ language: 'en', voice: amy });
    expect(trialOf(piper('a', 'fr'), 'de', [eva, siwis], true)).toEqual({
      language: 'fr',
      voice: siwis,
    });
    expect(trialOf(piper('a', 'de', 'gone'), 'de', [eva], true)).toBeNull();
  });

  it('leaves the browser its own voice, if it speaks', () => {
    expect(trialOf(browser(), 'de', [], true)).toEqual({ language: 'de', voice: null });
    expect(trialOf(browser('b', 'en'), 'de', [], true)).toEqual({ language: 'en', voice: null });
    expect(trialOf(browser(), 'de', [], false)).toBeNull();
  });
});
