import { describe, expect, it } from 'vitest'
import type { Voice } from './api'
import {
  defaultVoice,
  missingVoice,
  toggleMuted,
  voiceLanguages,
  withVoice,
} from './speechSettings'

const voices: Voice[] = [
  { id: 'de_DE-kerstin-low', language: 'de', engine: 'piper' },
  { id: 'de_DE-thorsten-medium', language: 'de', engine: 'piper' },
  { id: 'fr_FR-siwis-medium', language: 'fr', engine: 'piper' },
  { id: 'espeak-ng', language: null, engine: 'espeak-ng' },
]

describe('voiceLanguages', () => {
  it('lists the languages of the UI, then those with Piper voices', () => {
    expect(voiceLanguages(voices)).toEqual(['de', 'en', 'fr'])
    expect(voiceLanguages([])).toEqual(['de', 'en'])
  })
})

describe('defaultVoice', () => {
  it('is the first Piper voice of the language, else eSpeak NG', () => {
    expect(defaultVoice(voices, 'de')?.id).toBe('de_DE-kerstin-low')
    expect(defaultVoice(voices, 'en')?.id).toBe('espeak-ng')
    expect(defaultVoice([], 'en')).toBeNull()
  })
})

describe('withVoice', () => {
  const choice = { output: 'auto' as const, muted: [], voices: { de: 'espeak-ng' } }

  it('sets a language\'s voice or leaves it to the default', () => {
    expect(withVoice(choice, 'en', 'espeak-ng').voices).toEqual({
      de: 'espeak-ng',
      en: 'espeak-ng',
    })
    expect(withVoice(choice, 'de', null).voices).toEqual({})
    expect(choice.voices).toEqual({ de: 'espeak-ng' })
  })
})

describe('missingVoice', () => {
  it('names a chosen voice that no longer speaks the language', () => {
    expect(missingVoice({ de: 'gone' }, voices, 'de')).toBe('gone')
    expect(missingVoice({ de: 'fr_FR-siwis-medium' }, voices, 'de')).toBe('fr_FR-siwis-medium')
    expect(missingVoice({ de: 'espeak-ng' }, voices, 'de')).toBeNull()
    expect(missingVoice({}, voices, 'de')).toBeNull()
  })
})

describe('toggleMuted', () => {
  it('switches an event and keeps the list in the order of the events', () => {
    expect(toggleMuted(['penalty'], 'race_started')).toEqual(['race_started', 'penalty'])
    expect(toggleMuted(['race_started', 'penalty'], 'race_started')).toEqual(['penalty'])
  })
})
