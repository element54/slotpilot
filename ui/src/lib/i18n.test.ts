import { describe, expect, it } from 'vitest';
import { TextList, detectLanguage, labelText, languages, textIn, translate } from './i18n';
import de from './i18n/de';
import en from './i18n/en';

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

  it('names where the track logo shows, as the race views and certificates do', () => {
    expect(translate('en', 'profiles.logo_hint')).toBe(
      'Kept with the profile and in its download. Certificates show it, and so do the TV big screen, the timing tower, the analog designs, the tournament bracket, the winner screen and the screen after each heat, unless a display switches it off.',
    );
    expect(translate('de', 'profiles.logo_hint')).toBe(
      'Wird mit dem Profil gespeichert und heruntergeladen. Urkunden zeigen es, ebenso TV-Großbild, Timing-Tower, die analogen Designs, der Turnierbaum, der Siegerbildschirm und der Bildschirm nach jedem Lauf, wenn eine Anzeige es nicht ausschaltet.',
    );
  });

  it('says that planned driver changes count in every heat from its start', () => {
    expect(translate('en', 'profiles.change_plan_hint')).toBe(
      'The service hands each team car to the next driver at this interval; a change by hand starts the interval again. In a race in heats it counts in every heat from its start.',
    );
    expect(translate('de', 'profiles.change_plan_hint')).toBe(
      'Der Dienst übergibt jedes Teamauto in diesem Abstand an den nächsten Fahrer; ein Wechsel von Hand beginnt den Abstand neu. In Rennen in Läufen zählt er in jedem Lauf ab dessen Start.',
    );
  });

  it('sends to the menu entries for drivers and cars by their names', () => {
    expect(translate('en', 'setup.no_drivers_yet')).toBe(
      `Type a name to enter a guest. Add regular drivers under “${translate('en', 'roster.drivers')}” and cars under “${translate('en', 'roster.cars')}”.`,
    );
    expect(translate('de', 'setup.no_drivers_yet')).toBe(
      `Tippe einen Namen, um einen Gast einzutragen. Feste Fahrer legst du unter „${translate('de', 'roster.drivers')}“ an, Autos unter „${translate('de', 'roster.cars')}“.`,
    );
  });

  it('keeps to the German terms, not their dropped synonyms', () => {
    const dropped = [
      'Heat',
      'Frühstart',
      'Fahrzeug',
      'Ansagename',
      'Zwischenzeit',
      'Nachtanken',
      'Konstan',
      'Geisterfahrer',
      'Bahnrekord',
      'Sensor Start/Ziel',
      'Streckenprofil',
      'Vorbereitung',
      'Setup',
      'Rennabend',
      'Wertungslauf',
      'Wertungsläuf',
      'einlesen',
      'Einlesen',
      'eingelesen',
    ];
    for (const [key, value] of Object.entries(de)) {
      const text = typeof value === 'string' ? value : Object.values(value).join(' ');
      for (const word of dropped) {
        expect(text, `de ${key}`).not.toContain(word);
      }
    }
  });

  it('calls series, race days and their plans the same everywhere', () => {
    const texts = (all: Record<string, unknown>) =>
      Object.entries(all).map(
        ([key, value]) =>
          [
            key,
            // Without the names of its values.
            (typeof value === 'string' ? value : Object.values(value as object).join(' ')).replace(
              /\{\w+\}/g,
              '',
            ),
          ] as const,
      );
    // Templates are those of points, never the stored plans.
    const ofDays = /^(evening|race_days?|blocks\.evening)\./;
    for (const [key, text] of texts(de)) {
      expect(text, `de ${key}`).not.toMatch(/\bAbend/);
      if (ofDays.test(key)) expect(text, `de ${key}`).not.toContain('Vorlage');
    }
    for (const [key, text] of texts(en)) {
      expect(text, `en ${key}`).not.toMatch(/evening/i);
      if (ofDays.test(key)) expect(text, `en ${key}`).not.toMatch(/template/i);
      if (key.startsWith('series.')) expect(text, `en ${key}`).not.toMatch(/\brounds?\b/i);
    }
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

describe('TextList', () => {
  it('shows texts inside a text, each in its language', () => {
    const uses = new TextList([
      { key: 'profiles.occupancy.sensor', params: { lane: 1 } },
      { key: 'profiles.occupancy.refuel_exit', params: { lane: 1 } },
    ]);
    const params = { device: 'Due', input: 3, uses };
    expect(translate('de', 'profiles.occupancy.warning.input_shared', params)).toContain(
      '(Spur 1: Start/Ziel-Sensor, Spur 1: Tankzone Ausfahrt)',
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

describe('labelText', () => {
  const t = (key: string) => translate('de', key as keyof typeof de);

  it('gives the text of a key as the UI says it', () => {
    expect(labelText({ key: 'action.resume' }, t, 'de')).toBe('Fortsetzen');
  });

  it("gives a package's own text in the language, else in English, else in any", () => {
    expect(labelText({ text: 'Club TV' }, t, 'de')).toBe('Club TV');
    expect(labelText({ text: { de: 'Vereins-TV', en: 'Club TV' } }, t, 'de')).toBe('Vereins-TV');
    expect(labelText({ text: { fr: 'Télé', en: 'Club TV' } }, t, 'de')).toBe('Club TV');
    expect(labelText({ text: { fr: 'Télé' } }, t, 'de')).toBe('Télé');
    expect(textIn(undefined, 'de')).toBe('');
  });
});
