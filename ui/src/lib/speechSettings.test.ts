import { describe, expect, it } from 'vitest';
import type { CatalogVoice, Voice } from './api';
import {
  downloadPercent,
  downloadStep,
  entryName,
  languageName,
  statusText,
  tableNotes,
  toggleKindIn,
  uiCatalog,
  uploadPair,
  voiceLabel,
  voiceLanguages,
} from './speechSettings';
import type { EntryStatus, TableWarning } from './speechTable';
import { translate, type MessageKey, type Params } from './i18n';

const voices: Voice[] = [
  { id: 'de_DE-kerstin-low', language: 'de', engine: 'piper' },
  { id: 'de_DE-thorsten-medium', language: 'de', engine: 'piper' },
  { id: 'fr_FR-siwis-medium', language: 'fr', engine: 'piper' },
  { id: 'espeak-ng', language: null, engine: 'espeak-ng' },
];

const de = (key: MessageKey, params?: Params) => translate('de', key, params);

describe('languageName', () => {
  it('names a language in the language of the UI, else gives the code', () => {
    expect(languageName('en', 'de')).toBe('Englisch');
    expect(languageName('en', 'en')).toBe('English');
    expect(languageName('fr', 'de')).toBe('Französisch');
    expect(languageName('qqq', 'de')).toBe('qqq');
  });
});

describe('entryName', () => {
  it('says what speaks and which language', () => {
    expect(entryName({ kind: 'espeak-ng', language: 'en' }, de, 'de')).toBe('eSpeak NG, Englisch');
    expect(entryName({ kind: 'browser', language: null }, de, 'de')).toBe('Browser, Alle Sprachen');
  });
});

describe('statusText', () => {
  const text = (status: EntryStatus, language: string | null = null) =>
    statusText(status, { kind: 'piper', language }, de, 'de');

  it('says how an entry does', () => {
    expect(text({ kind: 'ready' })).toBe('bereit');
    expect(text({ kind: 'partly', ready: ['de'], missing: ['en'] })).toBe(
      'bereit für Deutsch, keine Stimme für Englisch',
    );
    expect(text({ kind: 'no_engine' })).toBe('Piper nicht gefunden');
  });

  it('says calmly that an entry is skipped for one with the same voice', () => {
    const german = { language: 'de', place: 1 };
    const of = (more: Partial<Extract<EntryStatus, { kind: 'same_voice' }>>) =>
      text({ kind: 'same_voice', same: [german], ready: [], missing: [], ...more });
    expect(of({})).toBe('übersprungen: dieselbe Stimme wie Platz 1');
    expect(of({ same: [german, { language: 'en', place: 1 }] })).toBe(
      'übersprungen: dieselbe Stimme wie Platz 1',
    );
    expect(of({ ready: ['en'] })).toBe(
      'bereit für Englisch; für Deutsch übersprungen: dieselbe Stimme wie Platz 1',
    );
    expect(of({ missing: ['en'] })).toBe(
      'für Deutsch übersprungen: dieselbe Stimme wie Platz 1; keine Stimme für Englisch',
    );
  });

  it('names the language of a pause where the entry has several', () => {
    const pauses = [
      { language: 'de', seconds: 42 },
      { language: 'en', seconds: 7 },
    ];
    expect(text({ kind: 'paused', pauses: pauses.slice(0, 1) }, 'de')).toBe(
      'pausiert nach Fehlern, noch 42 s',
    );
    expect(text({ kind: 'paused', pauses })).toBe(
      'für Deutsch pausiert nach Fehlern, noch 42 s; für Englisch pausiert nach Fehlern, noch 7 s',
    );
    // The service is trying it.
    const trying = [{ language: 'de', seconds: 0 }];
    expect(text({ kind: 'paused', pauses: trying }, 'de')).toBe(
      'pausiert nach Fehlern, wird gerade erneut versucht',
    );
    expect(text({ kind: 'paused', pauses: trying })).toBe(
      'für Deutsch pausiert nach Fehlern, wird gerade erneut versucht',
    );
  });
});

describe('tableNotes', () => {
  const notes = (...found: TableWarning[]) => tableNotes(found, de, 'de');

  it('warns only where a display stays silent', () => {
    expect(notes()).toEqual({ hints: [], warnings: [] });
    expect(notes({ kind: 'all_off' }).warnings).toHaveLength(1);
    expect(notes({ kind: 'nobody', language: 'en' }).warnings).toEqual([
      'Für Englisch spricht niemand.',
    ]);
    // The table itself says that it is empty.
    expect(notes({ kind: 'empty' })).toEqual({ hints: [], warnings: [] });
  });

  it('only hints at a computer without Piper, in one line for all languages', () => {
    const { hints, warnings } = notes(
      { kind: 'no_piper' },
      { kind: 'only_browser', language: 'de' },
      { kind: 'only_browser', language: 'en' },
    );
    expect(warnings).toEqual([]);
    expect(hints).toHaveLength(2);
    expect(hints[0]).toContain('der nächste Eintrag');
    expect(hints[1]).toContain('Deutsch und Englisch');
  });

  it('promises no next entry where nobody speaks', () => {
    const { hints } = notes({ kind: 'no_piper' }, { kind: 'nobody', language: 'de' });
    expect(hints).toHaveLength(1);
    expect(hints[0]).not.toContain('nächste');
  });
});

describe('voiceLabel', () => {
  it('names a Piper voice by its id, eSpeak NG by its name', () => {
    expect(voiceLabel(voices[0])).toBe('de_DE-kerstin-low');
    expect(voiceLabel(voices[3])).toBe('eSpeak NG');
  });
});

describe('voiceLanguages', () => {
  it('lists the languages of the UI, then those with Piper voices', () => {
    expect(voiceLanguages(voices)).toEqual(['de', 'en', 'fr']);
    expect(voiceLanguages([])).toEqual(['de', 'en']);
  });
});

describe('toggleKindIn', () => {
  it('switches an event and keeps the list in the order of the events', () => {
    expect(toggleKindIn(['penalty'], 'race_started')).toEqual(['race_started', 'penalty']);
    expect(toggleKindIn(['race_started', 'penalty'], 'race_started')).toEqual(['penalty']);
  });
});

describe('uiCatalog', () => {
  const voice = (id: string, language: string): CatalogVoice => ({
    id,
    language,
    locale: '',
    name: '',
    quality: 'medium',
    speakers: 1,
    size_bytes: 1,
  });

  it('offers only the languages of the UI, in their order', () => {
    const catalog = [
      voice('en_GB-alan-low', 'en'),
      voice('fr_FR-siwis-low', 'fr'),
      voice('de_DE-b', 'de'),
      voice('de_DE-a', 'de'),
    ];
    expect(uiCatalog(catalog).map((v) => v.id)).toEqual(['de_DE-a', 'de_DE-b', 'en_GB-alan-low']);
  });
});

describe('downloadPercent', () => {
  it('is how far a download got, whole percent', () => {
    const download = {
      id: 'x',
      language: 'de',
      state: 'running' as const,
      error: null,
      detail: null,
    };
    expect(downloadPercent({ ...download, done_bytes: 1, total_bytes: 3 })).toBe(33);
    expect(downloadPercent({ ...download, done_bytes: 0, total_bytes: 0 })).toBe(0);
    expect(downloadPercent({ ...download, done_bytes: 9, total_bytes: 3 })).toBe(100);
  });
});

describe('downloadStep', () => {
  it('is starting until the service downloads the voice asked for', () => {
    const before = {
      id: 'old',
      language: 'de',
      state: 'done' as const,
      done_bytes: 3,
      total_bytes: 3,
      error: null,
      detail: null,
    };
    expect(downloadStep('new', null)).toBe('starting');
    expect(downloadStep('new', before)).toBe('starting');
    expect(downloadStep('new', { ...before, id: 'new', state: 'running' })).toBe('running');
    expect(downloadStep('old', before)).toBe('done');
  });
});

describe('uploadPair', () => {
  const file = (name: string) => ({ name }) as File;

  it('finds the model and its config among the chosen files', () => {
    const pair = uploadPair([file('de_DE-x-low.onnx.json'), file('de_DE-x-low.onnx')]);
    expect(pair?.model.name).toBe('de_DE-x-low.onnx');
    expect(pair?.config.name).toBe('de_DE-x-low.onnx.json');
  });

  it('needs both, and of one voice', () => {
    expect(uploadPair([file('a.onnx')])).toBeNull();
    expect(uploadPair([file('a.onnx'), file('b.onnx.json')])).toBeNull();
    expect(uploadPair([file('a.onnx'), file('a.onnx.json'), file('b.onnx')])).toBeNull();
  });
});
