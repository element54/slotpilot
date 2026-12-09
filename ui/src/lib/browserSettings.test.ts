import { describe, expect, it } from 'vitest';
import { browserSettingsToSave, chosenPreset } from './browserSettings';

describe('browserSettingsToSave', () => {
  it('sends no preset unless one opens', () => {
    expect(browserSettingsToSave('off', 'tv')).toEqual({ open: 'off', preset: null });
    expect(browserSettingsToSave('home', 'tv')).toEqual({ open: 'home', preset: null });
    expect(browserSettingsToSave('preset', 'tv')).toEqual({ open: 'preset', preset: 'tv' });
  });

  it('has nothing to save while a preset is wanted but none chosen', () => {
    expect(browserSettingsToSave('preset', null)).toBeNull();
  });
});

describe('chosenPreset', () => {
  const presets = [{ slug: 'tv' }, { slug: 'tower' }];

  it('keeps the saved preset while it exists', () => {
    expect(chosenPreset('tower', presets)).toBe('tower');
  });

  it('chooses none for a preset that is gone, or none saved', () => {
    expect(chosenPreset('gone', presets)).toBeNull();
    expect(chosenPreset(null, presets)).toBeNull();
  });
});
