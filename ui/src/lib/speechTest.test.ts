import { describe, expect, it } from 'vitest';
import { sampleTexts, spokenSeconds } from './speechTest';

describe('sampleTexts', () => {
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
});

describe('spokenSeconds', () => {
  it('says how long the service took, in seconds', () => {
    expect(spokenSeconds(1_234, 'de')).toBe('1,2 s');
    expect(spokenSeconds(40, 'en')).toBe('0.0 s');
  });
});
