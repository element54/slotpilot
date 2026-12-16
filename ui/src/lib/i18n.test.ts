import { describe, expect, it } from 'vitest';
import { detectLanguage, languages, translate } from './i18n';
import de from './i18n/de';

describe('translate', () => {
  it('returns the text in the language', () => {
    expect(translate('de', 'action.resume')).toBe('Fortsetzen');
    expect(translate('en', 'action.resume')).toBe('Resume');
  });

  it('fills in parameters', () => {
    expect(translate('de', 'lane.name', { number: 2 })).toBe('Spur 2');
    expect(translate('en', 'mode.time', { minutes: 5 })).toBe('Time race · 5 min');
  });

  it('picks the plural form from count', () => {
    expect(translate('de', 'gap.laps', { count: 1 })).toBe('+1 Runde');
    expect(translate('de', 'gap.laps', { count: 3 })).toBe('+3 Runden');
    expect(translate('en', 'gap.laps', { count: 1 })).toBe('+1 lap');
    expect(translate('en', 'gap.laps', { count: 2 })).toBe('+2 laps');
  });

  it('has every text in every language', () => {
    for (const language of languages) {
      for (const key of Object.keys(de) as (keyof typeof de)[]) {
        expect(translate(language, key, { count: 2 }), `${language} ${key}`).not.toBe('');
      }
    }
  });

  it('sends readers to the handbook, not the README', () => {
    for (const language of languages) {
      for (const key of Object.keys(de) as (keyof typeof de)[]) {
        expect(translate(language, key, { count: 2 }), `${language} ${key}`).not.toMatch(/README/);
      }
    }
    expect(translate('en', 'profiles.box_number_hint')).toContain(
      'udev rule for the box (see the handbook, page “Hardware”).',
    );
    expect(translate('de', 'profiles.box_number_hint')).toContain(
      'udev-Regel für die Box (siehe Handbuch, Seite „Hardware“).',
    );
  });

  it('says that a connector test takes any device of the track profile, OSRP devices too', () => {
    expect(translate('en', 'connector_test.intro')).toContain(
      "A test of a device the chosen track profile uses (the same serial port, USB box, OSRP device or the Raspberry Pi's pins) takes its connection",
    );
    expect(translate('de', 'connector_test.intro')).toContain(
      'Ein Test eines Geräts, das das gewählte Bahnprofil nutzt (derselbe serielle Anschluss, dieselbe USB-Box, dasselbe OSRP-Gerät oder die Pins des Raspberry Pi), übernimmt dessen Anschluss',
    );
  });

  it('states the rule of a uid as validUid checks it', () => {
    expect(translate('en', 'profiles.devices.problem.uid', { device: 'A' })).toBe(
      'A: the uid is 2 to 16 hex digits, an even number of them.',
    );
    expect(translate('de', 'profiles.devices.problem.uid', { device: 'A' })).toBe(
      'A: Die uid besteht aus 2 bis 16 Hex-Ziffern, einer geraden Anzahl.',
    );
  });
});

describe('detectLanguage', () => {
  it('uses a saved choice', () => {
    expect(detectLanguage('de', ['en-US'])).toBe('de');
  });

  it('otherwise uses the first supported browser language', () => {
    expect(detectLanguage(null, ['fr-FR', 'de-AT', 'en'])).toBe('de');
    expect(detectLanguage('xx', ['en-GB'])).toBe('en');
  });

  it('falls back to English', () => {
    expect(detectLanguage(null, ['fr', 'it'])).toBe('en');
    expect(detectLanguage(null, [])).toBe('en');
  });
});
