import { describe, expect, it } from 'vitest';
import { CERTIFICATE_PLACEHOLDERS, CERTIFICATE_WORDS } from '../certificateDesign/vocabulary';
import { formatDate } from '../format';
import { translate, type Language, type MessageKey, type Params } from '../i18n';
import type { Snapshot } from '../protocol';
import { lane, snapshot, standing } from './testing';
import {
  VIEW_PLACEHOLDERS,
  VIEW_WORDS,
  filledViewText,
  placeholderChoices,
  runNameWanted,
  showsRaceClock,
  textProblem,
  textTicks,
  viewVocabulary,
  type ViewTextData,
} from './textPlaceholders';
import { timeOfDay } from './timeOfDay';

const tIn = (language: Language) => (key: MessageKey, params?: Params) =>
  translate(language, key, params);
const t = tIn('en');

/** 14:05:09 on 19 December 2026, on the display's clock. */
const now = new Date(2026, 11, 19, 14, 5, 9);

/** A race of 40 laps under way: lane 1 leads with 12 laps. */
const race = snapshot({
  elapsed_ms: 83_400,
  track: {
    ...snapshot().track,
    name: 'Club track',
    lanes: [
      lane('#e11d48', { driver: { name: 'Ann Lee', first_name: 'Ann' } as never }),
      lane('#2563eb', { driver: { name: 'Max Muster', first_name: 'Max' } as never }),
    ],
  },
  race_profile: { id: 'cup', name: 'Club cup' },
  standings: [standing(1, 12, { best_lap_ms: 4_500 }), standing(0, 11, { best_lap_ms: 4_321 })],
});

const data = (change: Partial<ViewTextData> = {}): ViewTextData => ({
  snapshot: race,
  t,
  language: 'en',
  now,
  runName: null,
  ...change,
});

/** `text` filled in from `race`, or from `of` changed so. */
const filled = (text: string, of: Partial<Snapshot> = {}, change: Partial<ViewTextData> = {}) =>
  filledViewText(text, data({ snapshot: { ...race, ...of } as Snapshot, ...change }));

describe('the placeholders of a race view', () => {
  it('shares the names it has with the certificates, which mean the same', () => {
    for (const name of ['event', 'location', 'date']) {
      expect(Object.keys(VIEW_PLACEHOLDERS), name).toContain(name);
      expect(Object.keys(CERTIFICATE_PLACEHOLDERS), name).toContain(name);
    }
    for (const word of ['date', 'driver', 'team', 'race'] as const) {
      expect(VIEW_WORDS[word], word).toBe(CERTIFICATE_WORDS[word]);
    }
    expect(Object.keys(viewVocabulary.names)).toEqual(Object.keys(VIEW_PLACEHOLDERS));
    expect(viewVocabulary.words).toEqual(Object.keys(VIEW_WORDS));
  });

  it('fills in what runs, the heat, the track, the event and the evening', () => {
    expect(filled('{session}')).toBe('Lap race · 40 laps');
    expect(filled('{kind}')).toBe('Race');
    expect(filled('{kind}', { kind: 'practice' })).toBe('Practice');
    expect(filled('{kind}', { kind: 'mini' })).toBe('Mini race');
    expect(filled('{location}')).toBe('Club track');
    expect(filled('{event}')).toBe('Club cup');
    expect(filled('{event}', {}, { runName: 'December night' })).toBe('December night');
    expect(filled('{event}', { kind: 'mini' })).toBe('Mini race');
    expect(filled('{evening}', { evening: { name: 'Friday cup' } as never })).toBe('Friday cup');
    expect(filled('{heat}|{evening}|{kind}')).toBe('||Race');
  });

  it('counts the laps as the lap counter does', () => {
    expect(filled('{lap}/{laps}, {laps_left} to go')).toBe('12/40, 28 to go');
    const timed = { mode: { kind: 'time', duration_ms: 600_000 } } as Partial<Snapshot>;
    expect(filled('{lap}|{laps}|{laps_left}', timed)).toBe('12||');
  });

  it('writes the times as the race clock does', () => {
    expect(filled('{clock}|{time_driven}|{time_left}')).toBe('01:23.4|01:23.4|');
    const timed = { mode: { kind: 'time', duration_ms: 600_000 } } as Partial<Snapshot>;
    expect(filled('{clock}|{time_driven}|{time_left}', timed)).toBe('08:37|01:23.4|08:37');
  });

  it('writes the race clock that ran on since the snapshot', () => {
    const later = { elapsedMs: 83_500 };
    expect(filled('{clock}|{time_driven}|{time_left}', {}, later)).toBe('01:23.5|01:23.5|');
    const timed = { mode: { kind: 'time', duration_ms: 600_000 } } as Partial<Snapshot>;
    expect(filled('{clock}|{time_left}', timed, { elapsedMs: 84_000 })).toBe('08:36|08:36');
  });

  it('writes the time of day and the date in the language of the display', () => {
    expect(filled('{time_of_day}')).toBe(timeOfDay(now, 'en', {}).time);
    expect(filled('{time_of_day|seconds}')).toBe(timeOfDay(now, 'en', { seconds: true }).time);
    expect(filled('{time_of_day}', {}, { language: 'de', t: tIn('de') })).toBe('14:05');
    expect(filled('{date}')).toBe(formatDate(now, 'en', 'long'));
    expect(filled('{date|short}')).toBe(formatDate(now, 'en', 'medium'));
    expect(filled('{date|weekday}')).toBe(formatDate(now, 'en', 'weekday'));
  });

  it('names the leader and the fastest lap once laps are driven', () => {
    expect(filled('{leader}')).toBe('Max Muster');
    expect(filled('{fastest_lap} {fastest_driver}')).toBe('4.321 Ann Lee');
    const team = {
      track: {
        ...race.track,
        lanes: [race.track.lanes[0], { ...race.track.lanes[1], team: { name: 'Night Owls' } }],
      },
    } as Partial<Snapshot>;
    expect(filled('{leader}', team)).toBe('Night Owls');
    const before: Partial<Snapshot> = {
      state: 'setup',
      standings: [standing(0, 0), standing(1, 0)],
    };
    expect(filled('{leader}|{fastest_lap}|{fastest_driver}|{kind}', before)).toBe('|||Race');
    const noLap = { standings: [standing(0, 0), standing(1, 0)] };
    expect(filled('{leader}|{fastest_lap}|{kind}', noLap)).toBe('||Race');
  });

  it('says the weather while it rains or a change comes', () => {
    expect(filled('{weather}|{kind}')).toBe('|Race');
    expect(filled('{weather}', { weather: { rain: true, coming: null } })).toBe('Rain');
    expect(
      filled('{weather}', { weather: { rain: true, coming: { rain: false, in_ms: 11_200 } } }),
    ).toBe('Dry in 12 s');
  });

  it("writes the words in the display's language", () => {
    expect(filled('{t:lap} {lap}')).toBe('Lap 12');
    expect(filled('{t:laps_to_go}: {laps_left}', {}, { t: tIn('de') })).toBe(
      `${translate('de', 'blocks.laps.to_go_caption')}: 28`,
    );
    for (const [word, key] of Object.entries(VIEW_WORDS)) {
      expect(filled(`{t:${word}}`), word).toBe(translate('en', key));
    }
  });

  it('leaves out a line whose placeholders are all empty', () => {
    expect(filled('{evening}\n{session}\n{t:weather}: {weather}\nFinals')).toBe(
      'Lap race · 40 laps\nFinals',
    );
  });

  it('shows a text without placeholders, or one against the rules, as written', () => {
    for (const text of [
      'Club Night Cup',
      'Line one\nLine two',
      'Prices {5 €}',
      '{nmae} on {location}',
      'Laps {lap',
      'a } b',
      '{t:hello} {lap}',
      '{date|long}',
    ]) {
      expect(filled(text), text).toBe(text);
    }
  });
});

describe('what a text of a race view needs', () => {
  it('ticks with the seconds or the minutes it shows of the clock', () => {
    expect(textTicks('Club Night Cup')).toBeNull();
    expect(textTicks('{session}')).toBeNull();
    expect(textTicks('{time_of_day}')).toBe('minute');
    expect(textTicks('{date|weekday}')).toBe('minute');
    expect(textTicks('{date}\n{time_of_day|seconds}')).toBe('second');
    expect(textTicks('{{time_of_day}}')).toBeNull();
    expect(textTicks('{nmae} {time_of_day}')).toBeNull();
  });

  it('follows the race clock only where a text shows it', () => {
    for (const text of ['{clock}', 'Left: {time_left}', '{lap}\n{time_driven}']) {
      expect(showsRaceClock(text), text).toBe(true);
    }
    for (const text of ['Club Night Cup', '{time_of_day|seconds}', '{{clock}}', '{clock} {nmae}']) {
      expect(showsRaceClock(text), text).toBe(false);
    }
  });

  it('reads the name of the run only for the race, where a text names the event', () => {
    expect(runNameWanted('{event}', 'live', false)).toBe(true);
    expect(runNameWanted('{event}', 'live', true)).toBe(false);
    expect(runNameWanted('{event}', 'replay', false)).toBe(false);
    expect(runNameWanted('{event}', 'sample', false)).toBe(false);
    expect(runNameWanted('{location}', 'live', false)).toBe(false);
    expect(runNameWanted('{event} {nmae}', 'live', false)).toBe(false);
  });
});

describe("the editor's check of a text", () => {
  it('takes a text without placeholders and one with known ones', () => {
    for (const text of ['', 'Club Night Cup', '{session}\n{t:lap} {lap}/{laps}', '{{x}}']) {
      expect(textProblem(text, t), text).toBeNull();
    }
  });

  it('tells a brace without its partner and an unknown placeholder', () => {
    expect(textProblem('Laps {lap', t)).toBe(
      translate('en', 'blocks.text.problem.brace', { open: '{{', close: '}}' }),
    );
    expect(textProblem('a } b', t)).toBe(
      translate('en', 'blocks.text.problem.brace', { open: '{{', close: '}}' }),
    );
    expect(textProblem('{nmae} on {location}', t)).toBe(
      translate('en', 'blocks.text.problem.unknown', { placeholder: '{nmae}' }),
    );
    expect(textProblem('{date|long}', t)).toContain('{date|long}');
  });
});

describe('the list to insert a placeholder from', () => {
  it('offers every placeholder with its formats and every word, each with a label', () => {
    const [values, words] = placeholderChoices(t);
    const written = Object.entries(VIEW_PLACEHOLDERS).flatMap(([name, formats]) => [
      `{${name}}`,
      ...formats.map((format) => `{${name}|${format}}`),
    ]);
    expect(values.options.map((option) => option.value)).toEqual(written);
    expect(words.options.map((option) => option.value)).toEqual(
      Object.keys(VIEW_WORDS).map((word) => `{t:${word}}`),
    );
    for (const option of [...values.options, ...words.options]) {
      expect(option.label, option.value).toContain(option.value);
      expect(option.label.length, option.value).toBeGreaterThan(option.value.length + 3);
    }
    expect(words.options[0].label).toBe('{t:lap} – Lap');
  });
});
