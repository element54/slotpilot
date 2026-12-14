import { describe, expect, it } from 'vitest';
import type { CatalogVoice, Voice } from './api';
import {
  defaultVoice,
  downloadPercent,
  downloadStep,
  formatSize,
  languageName,
  missingVoice,
  toggleKindIn,
  uiCatalog,
  uploadPair,
  voiceLabel,
  voiceLanguages,
  withVoice,
} from './speechSettings';
import { translate, type MessageKey, type Params } from './i18n';

const voices: Voice[] = [
  { id: 'de_DE-kerstin-low', language: 'de', engine: 'piper' },
  { id: 'de_DE-thorsten-medium', language: 'de', engine: 'piper' },
  { id: 'fr_FR-siwis-medium', language: 'fr', engine: 'piper' },
  { id: 'espeak-ng', language: null, engine: 'espeak-ng' },
];

describe('languageName', () => {
  it('names the languages of the UI, else gives the code', () => {
    const t = (key: MessageKey, params?: Params) => translate('en', key, params);
    expect(languageName('de', t)).toBe(translate('en', 'language.de'));
    expect(languageName('fr', t)).toBe('fr');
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

describe('defaultVoice', () => {
  it('is the first Piper voice of the language, else eSpeak NG', () => {
    expect(defaultVoice(voices, 'de')?.id).toBe('de_DE-kerstin-low');
    expect(defaultVoice(voices, 'en')?.id).toBe('espeak-ng');
    expect(defaultVoice([], 'en')).toBeNull();
  });
});

describe('withVoice', () => {
  const choice = {
    output: 'auto' as const,
    muted: [],
    short: [],
    prepare: true,
    pronunciations: {},
    voices: { de: 'espeak-ng' },
  };

  it("sets a language's voice or leaves it to the default", () => {
    expect(withVoice(choice, 'en', 'espeak-ng').voices).toEqual({
      de: 'espeak-ng',
      en: 'espeak-ng',
    });
    expect(withVoice(choice, 'de', null).voices).toEqual({});
    expect(choice.voices).toEqual({ de: 'espeak-ng' });
  });
});

describe('missingVoice', () => {
  it('names a chosen voice that no longer speaks the language', () => {
    expect(missingVoice({ de: 'gone' }, voices, 'de')).toBe('gone');
    expect(missingVoice({ de: 'fr_FR-siwis-medium' }, voices, 'de')).toBe('fr_FR-siwis-medium');
    expect(missingVoice({ de: 'espeak-ng' }, voices, 'de')).toBeNull();
    expect(missingVoice({}, voices, 'de')).toBeNull();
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

describe('formatSize', () => {
  it('says megabytes with one decimal in the language', () => {
    expect(formatSize(63_201_294, 'de')).toBe('63,2 MB');
    expect(formatSize(63_201_294, 'en')).toBe('63.2 MB');
    expect(formatSize(4_000, 'en')).toBe('0.1 MB');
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
