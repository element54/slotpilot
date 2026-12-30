import { describe, expect, it } from 'vitest';
import type {
  CertificateDesignSummary,
  PrintSettings,
  RaceResult,
  ResultEntry,
  SavedResult,
} from './api';
import { translate, type Language } from './i18n';
import {
  certificatesOf,
  chosenDesign,
  defaultTexts,
  designChoices,
  designs,
  digitScale,
  freshImageUrl,
  imagesOf,
  fitScale,
  isBuiltinDesign,
  ordinal,
  pageCss,
  pageOf,
  placeAndDate,
  preselected,
  previewSize,
  seriesCertificatesOf,
  seriesTexts,
  sheetScale,
  statsOf,
  subtitleOf,
  textsOf,
} from './certificates';
import { SLOTPILOT_PRINT_LOGO, certificateLogos, printTrackLogo } from './printLogo';

const tIn =
  (language: Language) =>
  (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate(language, key, params);
const t = tIn('en');
const de = tIn('de');

const entry = (patch: Partial<ResultEntry>): ResultEntry => ({
  position: 1,
  lane: 2,
  driver: { id: 1, name: 'Anna', short_name: 'ANN' },
  car: null,
  laps: 42,
  time_s: 754.567,
  best_lap_s: 8.912,
  penalty_s: 0,
  finished: true,
  heats: null,
  lap_times_s: [],
  ...patch,
});

const result = (patch: Partial<RaceResult>): RaceResult => ({
  format: 'slotpilot.result',
  version: 1,
  kind: 'race',
  heat: null,
  started_at: '2026-12-11T14:00:00Z',
  ended_at: '2026-12-11T14:20:00Z',
  track: { id: 'home', name: 'Home track' },
  race_profile: { id: 'long', name: 'Long lap race' },
  length: { kind: 'laps', laps: 42 },
  entries: [entry({})],
  events: [],
  ...patch,
});

describe('certificates', () => {
  it('offers five designs', () => {
    expect(designs).toEqual(['classic', 'motorsport', 'minimal', 'retro', 'kids']);
  });

  it("tells the designs built in from those of one's own", () => {
    for (const name of designs) expect(isBuiltinDesign(name)).toBe(true);
    expect(isBuiltinDesign('club-frame')).toBe(false);
    expect(isBuiltinDesign('')).toBe(false);
  });

  const own = (id: string, name: string, patch: Partial<CertificateDesignSummary> = {}) =>
    ({ id, name, version: '1.0.0', page: 'portrait', ...patch }) as CertificateDesignSummary;

  it("offers the designs built in first, then those of one's own by name", () => {
    const choices = designChoices(
      designs,
      [
        own('zebra', 'Zebra frame', { page: 'landscape' }),
        own('broken', 'Broken', {
          page: undefined,
          problem: { code: 'bad_value', detail: 'bad' },
        }),
        own('club', 'club frame'),
        own('award', 'Award'),
      ],
      'en',
    );
    expect(choices.map((choice) => choice.id)).toEqual([
      'classic',
      'motorsport',
      'minimal',
      'retro',
      'kids',
      'award',
      'club',
      'zebra',
    ]);
    expect(choices[0]).toEqual({ kind: 'builtin', id: 'classic', page: 'portrait' });
    expect(choices.at(-1)).toEqual({
      kind: 'own',
      id: 'zebra',
      name: 'Zebra frame',
      page: 'landscape',
    });
    // Two of the same name keep an order: by their id.
    expect(
      designChoices([], [own('b', 'Frame'), own('a', 'Frame')], 'de').map((c) => c.id),
    ).toEqual(['a', 'b']);
  });

  it('preselects the design chosen last, else the classic one', () => {
    const choices = designChoices(designs, [own('club', 'Club frame')], 'en');
    expect(chosenDesign('retro', choices)).toBe('retro');
    expect(chosenDesign('club', choices)).toBe('club');
    // A design of one's own that is gone, or not (yet) offered.
    expect(chosenDesign('deleted', choices)).toBe('classic');
    expect(chosenDesign('club', designChoices(designs, [], 'en'))).toBe('classic');
    expect(chosenDesign('', choices)).toBe('classic');
  });

  it('prints each design on an A4 page of its own orientation', () => {
    const choices = designChoices(
      designs,
      [own('wide', 'Wide', { page: 'landscape' }), own('tall', 'Tall')],
      'en',
    );
    expect(pageOf('classic', choices)).toBe('portrait');
    expect(pageOf('tall', choices)).toBe('portrait');
    expect(pageOf('wide', choices)).toBe('landscape');
    expect(pageOf('gone', choices)).toBe('portrait');
    expect(pageCss('portrait')).toBe('@page { size: A4 portrait; margin: 0; }');
    expect(pageCss('landscape')).toBe('@page { size: A4 landscape; margin: 0; }');
    expect(previewSize('portrait')).toEqual({ width: 35, height: 49.5 });
    expect(previewSize('landscape')).toEqual({ width: 49.5, height: 35 });
  });

  it('shows a page smaller where the window is narrower than it', () => {
    const portrait = { width: 210, height: 297 };
    expect(sheetScale(portrait, 312)).toBeCloseTo(312 / 793.7, 4);
    expect(sheetScale({ width: 297, height: 210 }, 793.7)).toBeCloseTo(210 / 297, 4);
    expect(sheetScale(portrait, 1600)).toBe(1);
    expect(sheetScale(portrait, 0)).toBe(1);
  });

  it('shows laps, total time, best lap and lane for races', () => {
    expect(statsOf(entry({}), { kind: 'race' }, 'en')).toEqual([
      { id: 'laps', value: '42' },
      { id: 'time', value: '12:34.567' },
      { id: 'best', value: '8.912 s' },
      { id: 'lane', value: '2' },
    ]);
    expect(statsOf(entry({}), { kind: 'heat' }, 'de')).toEqual([
      { id: 'laps', value: '42' },
      { id: 'time', value: '12:34,567' },
      { id: 'best', value: '8,912 s' },
      { id: 'lane', value: '2' },
    ]);
  });

  it('shows the metre lap next to the laps', () => {
    const laps = (language: Language, digits?: number) =>
      statsOf(entry({ metre_lap: 47 }), { kind: 'race' }, language, digits)[0];
    for (const language of ['de', 'en'] as const) {
      expect(laps(language)).toEqual({ id: 'laps', value: '42,47' });
      expect(laps(language, 3)).toEqual({ id: 'laps', value: '42,047' });
    }
  });

  it('shows the heats driven instead of a lane in the overall result of heats', () => {
    const overall = entry({ lane: null, heats: 4 });
    expect(statsOf(overall, { kind: 'meeting' }, 'en').map((stat) => stat.id)).toEqual([
      'laps',
      'time',
      'best',
      'heats',
    ]);
  });

  it('shows the best lap first in qualifying and practice, laps only if any', () => {
    expect(statsOf(entry({}), { kind: 'qualifying' }, 'en')).toEqual([
      { id: 'best', value: '8.912 s' },
      { id: 'laps', value: '42' },
      { id: 'lane', value: '2' },
    ]);
    const idle = entry({ laps: 0, best_lap_s: null, time_s: null });
    expect(statsOf(idle, { kind: 'practice' }, 'en')).toEqual([{ id: 'lane', value: '2' }]);
  });

  it('leaves out values an entry lacks', () => {
    const unfinished = entry({ time_s: null, best_lap_s: null, lane: null });
    expect(statsOf(unfinished, { kind: 'race' }, 'en')).toEqual([{ id: 'laps', value: '42' }]);
  });

  it('names teams with their drivers and shows no photo for them', () => {
    const team = entry({
      position: 2,
      team: { id: 4, name: 'Racers', short_name: 'RAC' },
      drivers: [
        { id: 1, name: 'Anna', short_name: 'ANN' },
        { id: 2, name: 'Bea', short_name: 'BEA' },
      ],
    });
    const [single, crew] = certificatesOf(result({ entries: [entry({}), team] }), 'en', t);
    expect(single).toMatchObject({
      index: 0,
      place: 1,
      name: 'Anna',
      team: false,
      drivers: [],
      photoDriver: 1,
    });
    expect(crew).toMatchObject({
      index: 1,
      place: 2,
      name: 'Racers',
      team: true,
      drivers: ['Anna', 'Bea'],
      photoDriver: null,
    });
  });

  it('shows the car with its scale, and an empty lane by its number', () => {
    const [withCar, nobody] = certificatesOf(
      result({
        entries: [
          entry({ car: { id: 3, name: 'Porsche 917K' }, scale: 32 }),
          entry({ position: 2, driver: null, car: { id: 4, name: 'Mini' } }),
        ],
      }),
      'en',
      t,
    );
    expect(withCar.car).toBe('Porsche 917K · 1:32');
    expect(nobody.car).toBe('Mini');
    expect(nobody.name).toBe('Lane 2');
    expect(nobody.photoDriver).toBeNull();
  });

  it('says of an imported result that a driver is unknown', () => {
    const saved = result({ entries: [entry({ driver: null })] });
    expect(certificatesOf(saved, 'en', t, true)[0].name).toBe('Unknown');
  });

  it('may show the photos of drivers, the images of cars and a logo', () => {
    const car = { id: 3, name: 'Porsche 917K' };
    const saved = result({
      track: { id: 'home track', name: 'Home track' },
      entries: [
        entry({ driver: { id: 7, name: 'Anna', short_name: 'ANN' }, car }),
        entry({ position: 2, driver: null, car }),
        entry({ position: 3, driver: null }),
      ],
    });
    const printed = certificatesOf(saved, 'en', t);
    expect(printed.map((certificate) => certificate.photoCar)).toEqual([3, 3, null]);
    expect(imagesOf(printed, null)).toEqual(['/api/drivers/7/photo', '/api/cars/3/photo']);
    expect(imagesOf(printed, '/api/print-logo?v=5')).toEqual([
      '/api/print-logo?v=5',
      '/api/drivers/7/photo',
      '/api/cars/3/photo',
    ]);
  });

  it("load the logo of each design offered, a design's own logo too", () => {
    const printed = certificatesOf(result({}), 'en', t);
    const designLogo = '/api/extensions/club/files/images/logo.svg?v=ab12';
    expect(certificateLogos(designLogo, null, '/api/tracks/club/logo', null)[0]).toBe(designLogo);
    expect(
      imagesOf(printed, '/api/print-logo?v=5', designLogo, null, '/api/print-logo?v=5'),
    ).toEqual(['/api/print-logo?v=5', designLogo, '/api/drivers/1/photo']);
    expect(freshImageUrl(designLogo, 1234)).toBe(designLogo);
  });

  it("show the logo for printouts, else the logo of the result's own track", () => {
    const saved = result({ track: { id: 'home track', name: 'Home track' } });
    const printed = certificatesOf(saved, 'en', t);
    const settings = (logo: string | null): PrintSettings => ({
      logo,
      track_logo: '/api/tracks/chosen/logo?v=2',
    });
    const logo = (logo: string | null) =>
      certificateLogos(
        null,
        settings(logo),
        printTrackLogo(settings(logo), { track_logo: '/api/tracks/home%20track/logo?v=1' }),
        null,
      );
    expect(logo('/api/print-logo?v=5')[0]).toBe('/api/print-logo?v=5');
    expect(logo(null)[0]).toBe('/api/tracks/home%20track/logo?v=1');
    expect(imagesOf(printed, ...logo(null))).toEqual([
      '/api/tracks/home%20track/logo?v=1',
      SLOTPILOT_PRINT_LOGO,
      '/api/drivers/1/photo',
    ]);
  });

  it('load images past the cache, unless their address carries a version', () => {
    expect(freshImageUrl('/api/drivers/7/photo', 1234)).toBe('/api/drivers/7/photo?v=1234');
    expect(freshImageUrl('/api/print-logo?v=5', 1234)).toBe('/api/print-logo?v=5');
    expect(freshImageUrl('/api/tracks/club/logo?v=3', 1234)).toBe('/api/tracks/club/logo?v=3');
  });

  it('chooses places 1 to 3 unless disqualified', () => {
    const entries = [1, 2, 3, 4, 5].map((position) => entry({ position }));
    entries[2] = entry({ position: 3, disqualified: true });
    expect([...preselected({ entries })]).toEqual([0, 1]);
    const tied = [entry({ position: 1 }), entry({ position: 1 }), entry({ position: 3 })];
    expect([...preselected({ entries: tied })]).toEqual([0, 1, 2]);
  });

  it('chooses places 1 to 4 of a tournament bracket, its shared places by the best', () => {
    const entries = [1, 2, 3, 4, 5, 6].map((position) => entry({ position }));
    entries[4] = entry({ position: 5, shared_place: { from: 5, to: 6 } });
    entries[5] = entry({ position: 6, shared_place: { from: 5, to: 6 } });
    expect([...preselected({ entries, ranking: 'bracket' })]).toEqual([0, 1, 2, 3]);
    const early = [1, 2, 3].map((position) =>
      entry({ position, shared_place: { from: 1, to: 2 } }),
    );
    early[2] = entry({ position: 3 });
    const saved = result({ entries: early, ranking: 'bracket' });
    expect(certificatesOf(saved, 'en', t).map((certificate) => certificate.place)).toEqual([
      1, 1, 3,
    ]);
  });

  it('writes places as ordinals', () => {
    expect(ordinal(1, 'de', de)).toEqual(['1', '.']);
    expect(ordinal(12, 'de', de)).toEqual(['12', '.']);
    expect(ordinal(1, 'en', t)).toEqual(['1', 'st']);
    expect(ordinal(2, 'en', t)).toEqual(['2', 'nd']);
    expect(ordinal(3, 'en', t)).toEqual(['3', 'rd']);
    expect(ordinal(11, 'en', t)).toEqual(['11', 'th']);
    expect(ordinal(22, 'en', t)).toEqual(['22', 'nd']);
  });

  it('fills in the texts from the result', () => {
    expect(defaultTexts(result({}), 'en', t)).toEqual({
      event: 'Long lap race',
      location: 'Home track',
      date: 'December 11, 2026',
      signature: 'Race control',
    });
    const mini = result({ mini: true, race_profile: { id: '', name: '' } });
    expect(defaultTexts(mini, 'de', de)).toEqual({
      event: 'Mini-Rennen',
      location: 'Home track',
      date: '11. Dezember 2026',
      signature: 'Rennleitung',
    });
  });

  it('prints the texts kept with the result, else the ones filled in', () => {
    const kept = { event: 'Club race', location: 'Cellar', date: 'today', signature: 'Board' };
    const saved = (certificate: SavedResult['certificate']): SavedResult => ({
      id: 1,
      run: 'r',
      name: null,
      result: result({}),
      certificate,
      consistency: [],
      imported: false,
      own_track: null,
      track_logo: null,
      data_import: null,
      counts_for_records: true,
      series: [],
      evening: null,
      overall: null,
    });
    expect(textsOf(saved(kept), 'en', t)).toEqual(kept);
    expect(textsOf(saved(null), 'en', t).event).toBe('Long lap race');
    // The name of the run is the event, until texts are kept.
    const named = { ...saved(null), name: 'Club race December' };
    expect(textsOf(named, 'en', t).event).toBe('Club race December');
    expect(textsOf({ ...named, certificate: kept }, 'en', t)).toEqual(kept);
  });

  it('fills in the name of the run as the event', () => {
    expect(defaultTexts(result({}), 'en', t, 'Club race December').event).toBe(
      'Club race December',
    );
    expect(defaultTexts(result({}), 'en', t, null).event).toBe('Long lap race');
  });

  it('names the run below the event unless it repeats it', () => {
    expect(subtitleOf(result({}), 'Club race', t)).toBe('Race');
    expect(subtitleOf(result({ kind: 'qualifying' }), 'Club race', t)).toBe('Qualifying');
    const mini = result({ mini: true });
    expect(subtitleOf(mini, 'Mini race', t)).toBe('');
  });

  it('joins place and date, either of which may be empty', () => {
    const texts = { event: '', location: 'Home', date: '11. Dezember 2026', signature: '' };
    expect(placeAndDate(texts, de)).toBe('Home, am 11. Dezember 2026');
    expect(placeAndDate({ ...texts, location: '' }, de)).toBe('11. Dezember 2026');
    expect(placeAndDate({ ...texts, date: '' }, de)).toBe('Home');
  });

  it('scales big place numbers and long lines to fit', () => {
    expect(digitScale(1)).toBe(1);
    expect(digitScale(2)).toBeLessThan(1);
    expect(digitScale(3)).toBeLessThan(digitScale(2));
    expect(fitScale(100, 200, 0.4)).toBe(1);
    expect(fitScale(200, 100, 0.4)).toBe(0.5);
    expect(fitScale(1000, 100, 0.4)).toBe(0.4);
    expect(fitScale(0, 100, 0.4)).toBe(1);
  });
});

describe('certificates of a series', () => {
  const detail = {
    series: {
      id: 1,
      name: 'Winter Cup',
      kind: 'drivers' as const,
      scheme: {},
      drop_results: 0,
      tie_break: 'places' as const,
      closed: false,
      rounds: [
        {
          id: 1,
          name: '',
          date: '2026-01-10',
          track: 'home',
          race: 1,
          qualifying: null,
          evening: null,
          cancelled: false,
        },
        {
          id: 2,
          name: '',
          date: '2026-02-14',
          track: 'club',
          race: 2,
          qualifying: null,
          evening: null,
          cancelled: false,
        },
      ],
      entrants: [],
      plan: [],
    },
    results: [],
    table: {
      rows: [
        {
          place: 1,
          total: 43,
          competitor: { id: 7, name: 'Anna Berg', short_name: 'ANN' },
          cells: [
            { points: 25, bonus: 0, place: 1, missed: false, disqualified: false, dropped: false },
            { points: 18, bonus: 0, place: 2, missed: false, disqualified: false, dropped: false },
          ],
        },
        {
          place: 2,
          total: 25,
          competitor: { id: 8, name: 'Bert', short_name: 'BER' },
          cells: [
            { points: 0, bonus: 0, place: null, missed: true, disqualified: false, dropped: false },
            { points: 25, bonus: 0, place: 1, missed: false, disqualified: false, dropped: false },
          ],
        },
      ],
    },
  };

  it('prints the place, points, wins and rounds driven of each row', () => {
    const [anna, bert] = seriesCertificatesOf(detail, 'en');
    expect(anna).toMatchObject({ index: 0, place: 1, name: 'Anna Berg', photoDriver: 7 });
    expect(anna.stats).toEqual([
      { id: 'points', value: '43' },
      { id: 'wins', value: '1' },
      { id: 'rounds', value: '2' },
    ]);
    expect(bert.stats[2]).toEqual({ id: 'rounds', value: '1' });
    const teams = seriesCertificatesOf(
      { ...detail, series: { ...detail.series, kind: 'teams' as const } },
      'en',
    );
    expect(teams[0]).toMatchObject({ team: true, photoDriver: null });
  });

  it("show the logo for printouts, else the chosen track's logo, else SlotPilot's", () => {
    const printed = seriesCertificatesOf(detail, 'en');
    const logo = (settings: PrintSettings | null) =>
      certificateLogos(null, settings, printTrackLogo(settings), null);
    const chosen = '/api/tracks/club/logo?v=3';
    expect(logo({ logo: '/api/print-logo?v=5', track_logo: chosen })[0]).toBe(
      '/api/print-logo?v=5',
    );
    expect(logo({ logo: null, track_logo: chosen })[0]).toBe(chosen);
    expect(logo({ logo: null, track_logo: null })).toEqual([SLOTPILOT_PRINT_LOGO]);
    expect(logo(null)).toEqual([SLOTPILOT_PRINT_LOGO]);
    expect(imagesOf(printed, ...logo({ logo: null, track_logo: chosen }))).toEqual([
      chosen,
      SLOTPILOT_PRINT_LOGO,
      '/api/drivers/7/photo',
      '/api/drivers/8/photo',
    ]);
  });

  it('fills in the series, the last day driven and race control', () => {
    expect(seriesTexts(detail, 'en', t)).toEqual({
      event: 'Winter Cup',
      location: '',
      date: 'February 14, 2026',
      signature: 'Race control',
    });
  });

  /** The day printed with `days` in place of the series' rounds, whose
   * races began at `started`, by result. */
  const printedDay = (days: object[], started: Record<number, string> = {}) => {
    const [first] = detail.series.rounds;
    const rounds = days.map((day, index) => ({ ...first, id: index + 1, ...day }));
    const results = Object.entries(started).map(([id, started_at]) => ({
      id: Number(id),
      name: null,
      kind: 'race' as const,
      started_at,
      track: { id: 'home', name: 'Home' },
      imported: false,
    }));
    return seriesTexts({ series: { ...detail.series, rounds }, results }, 'en', t).date;
  };

  it('take the last day driven, not one ahead, cancelled or without a race', () => {
    const driven = { date: '2026-02-14', race: 2 };
    expect(printedDay([driven, { date: '2026-03-21', race: null }])).toBe('February 14, 2026');
    expect(printedDay([driven, { date: '2026-03-21', race: null, qualifying: 5 }])).toBe(
      'February 14, 2026',
    );
    expect(printedDay([driven, { date: '2026-03-21', race: 3, cancelled: true }])).toBe(
      'February 14, 2026',
    );
    expect(printedDay([{ date: '2026-03-07', race: 3 }, driven])).toBe('March 7, 2026');
  });

  it('take no day before the first one is driven', () => {
    expect(printedDay([{ date: '2026-03-21', race: null }])).toBe('');
    expect(printedDay([])).toBe('');
  });

  it('take the day of the race where none was planned or it came before that', () => {
    const planned = { date: '2026-02-14', race: 2 };
    expect(printedDay([planned, { date: null, race: 3 }], { 3: '2026-03-07T12:00:00Z' })).toBe(
      'March 7, 2026',
    );
    expect(printedDay([planned], { 2: '2026-02-10T12:00:00Z' })).toBe('February 10, 2026');
    // Driven past midnight, it is still the day planned.
    expect(printedDay([planned], { 2: '2026-02-15T12:00:00Z' })).toBe('February 14, 2026');
  });
});
