/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type {
  CertificateDesignDetail,
  CertificateField,
  CertificateTexts,
  EveningDetail,
  RaceResult,
  ResultEntry,
} from '../api';
import { certificatesOf, seriesCertificatesOf, type Certificate } from '../certificates';
import { eveningCertificatesOf } from '../evening';
import { translate } from '../i18n';
import { SLOTPILOT_PRINT_LOGO, certificateLogos } from '../printLogo';
import {
  backgroundImage,
  balanceStyle,
  boxStyle,
  imageFrame,
  runsOut,
  rotateStyle,
  shapeStyle,
  valueColumns,
  valueIcon,
  valueLook,
  spacingStyle,
  designFile,
  designFontCss,
  designLogo,
  fieldImage,
  fieldText,
  fieldValues,
  fieldTops,
  fitOptions,
  drawnScale,
  savedRoom,
  followedIndex,
  fontStack,
  frameStyle,
  imageStyle,
  labelStyle,
  placeParts,
  placeScale,
  placeStyles,
  valignStyle,
  valuesBlockStyle,
  ownFamilyName,
  textStyle,
  type DesignData,
} from './render';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);
const origin = 'http://localhost:8080';

const manifest = JSON.parse(
  readFileSync(
    new URL('../../../../schemas/examples/extension.v1.certificate.json', import.meta.url),
    'utf8',
  ),
) as { certificates: ({ id: string; name: string } & CertificateDesignDetail['design'])[] };
const { id: _id, name: _name, ...design } = manifest.certificates[0]!;

const url = (path: string) => `/api/extensions/club-frame/files/${path}?v=0123456789abcdef`;
const detail: CertificateDesignDetail = {
  id: 'club-frame/certificate',
  name: 'Club frame',
  version: '1.0.0',
  own: false,
  design,
  files: Object.fromEntries(
    ['images/frame.svg', 'images/club.svg', 'fonts/club-serif.woff2', 'images/sponsor.png'].map(
      (path) => [path, url(path)],
    ),
  ),
  other_files: [],
};

const certificate: Certificate = {
  index: 0,
  place: 2,
  name: 'Anna Berg',
  drivers: [],
  team: false,
  car: 'Porsche 917K · 1:32',
  photoDriver: 7,
  photoCar: 3,
  stats: [{ id: 'laps', value: '42' }],
};
const texts: CertificateTexts = {
  event: 'Club race December',
  location: 'Home track',
  date: '11 December 2026',
  signature: 'Race control',
};
const data: DesignData = {
  certificate,
  texts,
  subtitle: 'Final',
  photo: '/api/drivers/7/photo?v=1',
  carImage: '/api/cars/3/photo?v=1',
  logo: '/api/print-logo?v=5',
  language: 'en',
  t,
};

const style = {
  font: { family: 'Inter', weight: 400, style: 'normal' as const },
  size: 20,
  min_size: 10,
  color: '#000000',
  align: 'center' as const,
};
const frame = { x: 10, y: 20, width: 100, height: 12.5 };
const text = (kind: string, extra: object = {}) =>
  ({ kind, ...frame, ...style, ...extra }) as CertificateField;
const image = (kind: string, extra: object = {}) =>
  ({ kind, ...frame, fit: 'contain', ...extra }) as CertificateField;

describe('what a field shows', () => {
  it('shows the texts of the certificate', () => {
    const shown = (kind: string, over: Partial<DesignData> = {}, extra: object = {}) =>
      fieldText(text(kind, extra), { ...data, ...over });
    expect(shown('text', {}, { text: 'Certificate\nof honour' })).toBe('Certificate\nof honour');
    expect(shown('place')).toBe('2nd');
    expect(
      shown('place', { language: 'de', t: (key, params) => translate('de', key, params) }),
    ).toBe('2.');
    expect(shown('name')).toBe('Anna Berg');
    expect(shown('car')).toBe('Porsche 917K · 1:32');
    expect(shown('car', { certificate: { ...certificate, car: null } })).toBe('');
    expect(shown('run')).toBe('Final');
    expect(shown('event')).toBe('Club race December');
    expect(shown('location')).toBe('Home track');
    expect(shown('date')).toBe('11 December 2026');
    expect(shown('signature', {}, { line_color: '#000' })).toBe('Race control');
    expect(fieldText(image('logo'), data)).toBe('');
  });

  it("shows a team's drivers, and nothing for a single driver", () => {
    const team = { ...certificate, name: 'Red Team', team: true, drivers: ['Anna', 'Bert'] };
    expect(fieldText(text('drivers'), { ...data, certificate: team })).toBe('Anna · Bert');
    expect(fieldText(text('drivers'), data)).toBe('');
  });

  it('shows the images given, and nothing for one missing', () => {
    expect(fieldImage(image('driver_photo'), data, detail, origin)).toBe(data.photo);
    expect(fieldImage(image('car_image'), data, detail, origin)).toBe(data.carImage);
    expect(fieldImage(image('logo'), data, detail, origin)).toBe(data.logo);
    const none = { ...data, photo: null, carImage: null, logo: null };
    expect(fieldImage(image('driver_photo'), none, detail, origin)).toBeNull();
    expect(fieldImage(image('car_image'), none, detail, origin)).toBeNull();
    expect(fieldImage(image('logo'), none, detail, origin)).toBeNull();
    expect(fieldImage(text('name'), data, detail, origin)).toBeNull();
  });

  it("shows the package's own images from where they are served, and only from there", () => {
    const sponsor = image('image', { file: 'images/sponsor.png' });
    expect(fieldImage(sponsor, data, detail, origin)).toBe(url('images/sponsor.png'));
    const missing = image('image', { file: 'images/other.png' });
    expect(fieldImage(missing, data, detail, origin)).toBeNull();
    const elsewhere = { ...detail, files: { 'images/sponsor.png': 'https://example.com/a.png' } };
    expect(fieldImage(sponsor, data, elsewhere, origin)).toBeNull();
    // A draft's file not saved yet.
    const draft = { ...detail, files: { 'images/sponsor.png': `blob:${origin}/0a1b-2c3d` } };
    expect(fieldImage(sponsor, data, draft, origin)).toBe(`blob:${origin}/0a1b-2c3d`);
    expect(backgroundImage(detail, origin)).toBe(url('images/frame.svg'));
    expect(
      backgroundImage({ ...detail, design: { ...detail.design, background: undefined } }, origin),
    ).toBeNull();
    expect(designFile(detail, 'fonts/club-serif.woff2', origin)).toBe(
      url('fonts/club-serif.woff2'),
    );
    expect(designFile(detail, undefined, origin)).toBeNull();
  });

  it("puts the design's own logo first in the logo field's chain", () => {
    const own = designLogo(detail, origin);
    expect(own).toBe(url('images/club.svg'));
    const settings = { logo: '/api/print-logo?v=5', track_logo: '/api/tracks/home/logo?v=2' };
    expect(certificateLogos(own, settings, settings.track_logo, null)[0]).toBe(own);
    const plain = { ...detail, design: { ...detail.design, logo: undefined } };
    expect(designLogo(plain, origin)).toBeNull();
    expect(
      certificateLogos(designLogo(plain, origin), settings, settings.track_logo, null)[0],
    ).toBe(settings.logo);
    expect(
      certificateLogos(null, { logo: null, track_logo: null }, settings.track_logo, null)[0],
    ).toBe(settings.track_logo);
    expect(certificateLogos(null, { logo: null, track_logo: null }, null, null)).toEqual([
      SLOTPILOT_PRINT_LOGO,
    ]);
    // The field shows the end of the chain, as the print view gives it.
    expect(fieldImage(image('logo'), { ...data, logo: own }, detail, origin)).toBe(own);
  });
});

describe('the values block', () => {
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
  const result = (kind: RaceResult['kind']): RaceResult => ({
    format: 'slotpilot.result',
    version: 1,
    kind,
    heat: null,
    started_at: '2026-12-11T14:00:00Z',
    ended_at: '2026-12-11T14:20:00Z',
    track: { id: 'home', name: 'Home track' },
    race_profile: { id: 'long', name: 'Long lap race' },
    length: { kind: 'laps', laps: 42 },
    entries: [entry({})],
    events: [],
  });
  const values = (certificate: Certificate) => fieldValues({ ...data, certificate });
  const labels = (certificate: Certificate) => values(certificate).map((value) => value.label);

  it('shows what the built-in designs show for a race', () => {
    const [race] = certificatesOf(result('race'), 'en', t);
    expect(values(race)).toEqual([
      { id: 'laps', label: 'Laps', value: '42' },
      { id: 'time', label: 'Total time', value: '12:34.567' },
      { id: 'best', label: 'Best lap', value: '8.912 s' },
      { id: 'lane', label: 'Lane', value: '2' },
    ]);
  });

  it('shows the best lap first for practice and qualifying', () => {
    const [practice] = certificatesOf(result('practice'), 'en', t);
    expect(labels(practice)).toEqual(['Best lap', 'Laps', 'Lane']);
  });

  it("shows a series' points, wins and rounds", () => {
    const [row] = seriesCertificatesOf(
      {
        series: { kind: 'drivers' } as never,
        table: {
          rows: [
            {
              place: 1,
              total: 43,
              competitor: { id: 7, name: 'Anna Berg', short_name: 'ANN' },
              cells: [
                {
                  points: 25,
                  bonus: 0,
                  place: 1,
                  missed: false,
                  disqualified: false,
                  dropped: false,
                },
              ],
            },
          ],
        } as never,
      },
      'en',
    );
    expect(values(row)).toEqual([
      { id: 'points', label: 'Points', value: '43' },
      { id: 'wins', label: 'Wins', value: '1' },
      { id: 'rounds', label: 'Race days', value: '1' },
    ]);
  });

  it("shows an evening's pole and fastest lap, and nothing without them", () => {
    const row = {
      competitor: { key: 'd1', name: 'Anna', short_name: 'ANN', driver: 1, team: false },
      place: 1,
      place_to: null,
      disqualified: false,
      cells: [null, { place: 1, place_to: null, laps: 5, best_lap_s: 7.6, disqualified: false }],
      pole: true,
      best_lap_s: 7.5,
      fastest_lap: true,
    };
    const overview = { pole_from: 1, rows: [row, { ...row, pole: false, fastest_lap: false }] };
    const [first, second] = eveningCertificatesOf(
      { overview } as unknown as Pick<EveningDetail, 'overview'>,
      'en',
    );
    expect(labels(first)).toEqual(['Pole position', 'Fastest lap']);
    expect(values(second)).toEqual([]);
  });
});

describe('fonts', () => {
  it('gives fonts of its own names of their own, before bundled ones of the same name', () => {
    expect(ownFamilyName('club-frame/certificate', 0)).toBe(
      'slotpilot-certificate-club-frame_certificate-0',
    );
    const club = { family: 'Club Serif', weight: 700, style: 'normal' as const };
    expect(fontStack(club, detail)).toBe(
      '"slotpilot-certificate-club-frame_certificate-0", system-ui, sans-serif',
    );
    const inter = { family: 'Inter', weight: 400, style: 'normal' as const };
    expect(fontStack(inter, detail)).toBe('"Inter", system-ui, sans-serif');
    expect(fontStack({ ...inter, family: 'serif' }, detail)).toBe('serif');
    const ownInter = {
      ...detail,
      design: {
        ...detail.design,
        fonts: [...detail.design.fonts, { family: 'Inter', files: [{ file: 'fonts/i.woff2' }] }],
      },
    };
    expect(fontStack(inter, ownInter)).toBe(
      '"slotpilot-certificate-club-frame_certificate-1", system-ui, sans-serif',
    );
    // Anything else (a draft against the rules) as the default.
    expect(fontStack({ ...inter, family: 'Arial' }, detail)).toBe('"Inter", system-ui, sans-serif');
    expect(fontStack({ ...inter, family: 'a"; x' }, detail)).toBe('"Inter", system-ui, sans-serif');
  });

  it("names a draft's fonts apart from saved designs", () => {
    expect(ownFamilyName('', 2)).toBe('slotpilot-certificate-draft-2');
    expect(ownFamilyName('Bad Id"', 0)).toBe('slotpilot-certificate-draft-0');
    // The `/` of a part's id is a `_`, which no id has: never two alike.
    expect(ownFamilyName('a-b/c', 0)).not.toBe(ownFamilyName('a/b-c', 0));
  });

  it('declares its own fonts from allowed addresses only', () => {
    const css = designFontCss(detail, origin);
    expect(css).toContain('font-family: "slotpilot-certificate-club-frame_certificate-0";');
    expect(css).toContain(`src: url("${url('fonts/club-serif.woff2')}") format("woff2");`);
    expect(css).toContain('font-weight: 400 700;');
    expect(css).toContain('font-style: normal;');
    const elsewhere = {
      ...detail,
      files: { ...detail.files, 'fonts/club-serif.woff2': 'https://example.com/f.woff2' },
    };
    expect(designFontCss(elsewhere, origin)).not.toContain(
      'slotpilot-certificate-club-frame_certificate-0',
    );
    expect(designFontCss(elsewhere, origin)).not.toContain('example.com');
    const blob = `blob:${origin}/0a1b`;
    const draft = { ...detail, files: { ...detail.files, 'fonts/club-serif.woff2': blob } };
    expect(designFontCss(draft, origin)).toContain(`src: url("${blob}");`);
  });

  it('leaves out weights and styles against the rules', () => {
    const odd = {
      ...detail,
      design: {
        ...detail.design,
        fonts: [
          {
            family: 'Club Serif',
            files: [{ file: 'fonts/club-serif.woff2', weight: '400;}', style: 'oblique' as never }],
          },
        ],
      },
    };
    const css = designFontCss(odd, origin);
    expect(css).toContain('slotpilot-certificate-club-frame_certificate-0');
    expect(css).not.toContain('font-weight');
    expect(css).not.toContain('font-style');
  });

  it('declares the bundled fonts its fields use that not every page has', () => {
    const tangerine = {
      ...detail,
      design: {
        ...detail.design,
        fonts: [],
        fields: [
          text('name', { font: { family: 'Tangerine', weight: 700, style: 'normal' } }),
          text('event'),
        ],
      },
    };
    const css = designFontCss(tangerine, origin);
    expect(css).toContain('font-family: "Tangerine";');
    expect(css).toContain('src: url("/fonts/');
    // Inter is on every page already.
    expect(css).not.toContain('"Inter"');
  });
});

describe('styles', () => {
  it('places a field in mm', () => {
    expect(frameStyle(text('name'))).toBe('left: 10mm; top: 20mm; width: 100mm; height: 12.5mm;');
  });

  it('sets a text in pt, its font, colour and alignment', () => {
    const field = text('name', {
      font: { family: 'Club Serif', weight: 700, style: 'italic' },
      size: 36,
      color: '#1f2937',
      align: 'left',
    });
    expect(textStyle(field, detail)).toBe(
      'font-family: "slotpilot-certificate-club-frame_certificate-0", system-ui, sans-serif; ' +
        'font-weight: 700; font-style: italic; font-size: 36pt; color: #1f2937; text-align: left; ' +
        'line-height: 1.15;',
    );
  });

  it('sets the line height, letter spacing and capitals, and a scale of the size', () => {
    const field = text('place', { line_height: 0.9, letter_spacing: -0.06, uppercase: true });
    expect(textStyle(field, detail, 0.7)).toBe(
      'font-family: "Inter", system-ui, sans-serif; font-weight: 400; font-style: normal; ' +
        'font-size: 14pt; color: #000000; text-align: center; line-height: 0.9; ' +
        'text-transform: uppercase;',
    );
    expect(spacingStyle(field)).toBe('letter-spacing: -0.06em; text-indent: -0.06em;');
    expect(spacingStyle(text('name'))).toBe('');
    expect(valignStyle(text('name', { valign: 'top' }))).toBe(
      'margin-top: 0; margin-bottom: auto;',
    );
    expect(valignStyle(text('name', { valign: 'bottom' }))).toBe(
      'margin-top: auto; margin-bottom: 0;',
    );
    expect(valignStyle(text('name'))).toBe('');
  });

  it("balances a centred text's letter spacing unless told not to", () => {
    expect(balanceStyle(text('name', { letter_spacing: 0.2 }))).toBe('text-indent: 0.2em;');
    expect(balanceStyle(text('name', { letter_spacing: 0.2, balance_spacing: false }))).toBe('');
    expect(balanceStyle(text('name', { letter_spacing: 0.2, align: 'left' }))).toBe('');
    expect(balanceStyle(text('name'))).toBe('');
    expect(balanceStyle(text('values', { letter_spacing: 0 }), 0.22)).toBe('text-indent: 0.22em;');
  });

  it('writes nothing against the rules into the style', () => {
    const field = text('name', {
      font: { family: 'Inter', weight: '7;x', style: 'x' },
      size: 'big',
      color: 'red;}',
      align: 'justify',
    });
    expect(textStyle(field, detail)).toBe(
      'font-family: "Inter", system-ui, sans-serif; font-weight: 400; font-style: normal; ' +
        'color: #000000; text-align: center; line-height: 1.15;',
    );
    expect(frameStyle({ ...text('name'), x: '1;' } as never)).toBe(
      'top: 20mm; width: 100mm; height: 12.5mm;',
    );
  });

  it('shrinks a text down to its smallest size, then wraps it there', () => {
    expect(fitOptions(text('name', { size: 36, min_size: 18 }))).toEqual({ min: 0.5, wrap: 0.5 });
    expect(fitOptions(text('name', { size: 20, min_size: 20 }))).toEqual({ min: 1, wrap: 1 });
    expect(fitOptions(text('name', { size: 40, min_size: 18, wrap_size: 28 }))).toEqual({
      min: 0.45,
      wrap: 0.7,
    });
  });

  it('draws a values block with its lines, room and labels', () => {
    const values = text('values', {
      layout: 'row',
      label_size: 8.5,
      label_color: '#a8802f',
      label_font: { family: 'Inter', weight: 400, style: 'normal' },
      label_letter_spacing: 0.22,
      label_uppercase: true,
      label_gap: 1,
      rule_color: '#d9c18a',
      rule_width: 0.3,
      divider_width: 0.2,
      padding: 3,
      size: 17,
    });
    expect(valuesBlockStyle(values)).toBe(
      'border-top: 0.3mm solid #d9c18a; border-bottom: 0.3mm solid #d9c18a; padding-block: 3mm; ' +
        '--divider: 0.2mm solid #d9c18a; --label-gap: 1mm;',
    );
    expect(labelStyle(values, detail)).toBe(
      'font-family: "Inter", system-ui, sans-serif; font-weight: 400; font-style: normal; ' +
        'font-size: 0.5em; color: #a8802f; letter-spacing: 0.22em; text-transform: uppercase;',
    );
    expect(
      valuesBlockStyle({ ...values, layout: 'table', rule_width: 0, padding: 1.6 } as never),
    ).toBe('--cell-padding: 1.6mm; --divider: 0.2mm solid #d9c18a; --label-gap: 1mm;');
  });

  it('places an image in its field', () => {
    expect(imageStyle(image('logo', { align: 'left', valign: 'top' }))).toBe(
      'object-position: left top;',
    );
    expect(imageStyle(image('logo'))).toBe('object-position: center center;');
  });

  it("styles a place's suffix and word against its number", () => {
    const place = text('place', {
      color: '#111111',
      suffix: { scale: 0.3, color: '#e0301e', gap: 0.15 },
      word: { size: 26, color: '#111111', gap: 6, letter_spacing: -0.01 },
    });
    expect(placeStyles(place)).toEqual({
      plain: false,
      suffix: 'font-size: 0.3em; color: #e0301e; margin-left: 0.15em; letter-spacing: normal;',
      word: 'font-size: 26pt; color: #111111; margin-left: 6mm; letter-spacing: -0.01em;',
    });
    expect(
      placeStyles(text('place', { suffix: { scale: 1, color: '#000000', gap: 0 } })).plain,
    ).toBe(true);
    expect(placeScale(text('place', { scale_by_digits: true }), data)).toBe(1);
    const tenth = { ...data, certificate: { ...certificate, place: 10 } };
    expect(placeScale(text('place', { scale_by_digits: true }), tenth)).toBe(0.7);
    expect(placeScale(text('place'), tenth)).toBe(1);
    expect(placeParts(tenth)).toEqual({ number: '10', suffix: 'th' });
  });
});

describe('fields following others', () => {
  const box = (extra: object) => ({ kind: 'box', x: 0, width: 10, color: '#000', ...extra });
  const fields = [
    box({ id: 'top', y: 10, height: 5 }),
    box({ follows: { gap: 2 }, height: 4 }),
    box({ follows: { gap: 1 }, height: 3 }),
    box({ follows: { field: 'top', gap: -5 }, height: 5 }),
    box({ y: 50, height: 5 }),
    box({ follows: { gap: 1 }, height: 5 }),
  ] as CertificateField[];

  it('start below the field they follow, with its gap', () => {
    expect(fieldTops(fields, () => true)).toEqual([10, 17, 22, 10, 50, 56]);
  });

  it('move up where a field shows nothing, its gap left out too', () => {
    expect(fieldTops(fields, (index) => index !== 1)).toEqual([10, 17, 16, 10, 50, 56]);
    expect(fieldTops(fields, (index) => index !== 1 && index !== 4)).toEqual([
      10, 17, 16, 10, 50, 51,
    ]);
    expect(fieldTops(fields, (index) => index !== 0)).toEqual([10, 12, 17, 5, 50, 56]);
  });

  it('move up by the room a field aligned to the top leaves free below its text', () => {
    const saved = (index: number) => (index === 1 ? 1.5 : 0);
    expect(fieldTops(fields, () => true, saved)).toEqual([10, 17, 20.5, 10, 50, 56]);
    expect(savedRoom(72, 66)).toBe(6);
    expect(savedRoom(72, 100)).toBe(0);
  });

  it('are measured at the full size of a page drawn smaller', () => {
    expect(drawnScale(312, 793.7)).toBeCloseTo(0.3931, 4);
    expect(drawnScale(793.69, 793.7)).toBe(1);
    expect(drawnScale(0, 793.7)).toBe(1);
  });

  it('draw a field that follows nothing it may at the top', () => {
    expect(
      fieldTops([box({ follows: { field: 'none' }, height: 5 })] as never, () => true),
    ).toEqual([0]);
    expect(followedIndex(fields, 3)).toBe(0);
    expect(followedIndex(fields, 1)).toBe(0);
    expect(followedIndex(fields, 0)).toBe(-1);
  });
});

describe('placeholders of a text', () => {
  const free = (value: string, over: Partial<DesignData> = {}) =>
    fieldText(text('text', { text: value }), { ...data, ...over });

  it('fill in the certificate and the words of its language', () => {
    expect(free('{t:awarded_to} {name}, {place}')).toBe('is awarded to Anna Berg, 2nd');
    expect(free('{location_date}')).toBe('Home track, 11 December 2026');
    expect(free('{location_date}', { texts: { ...texts, location: '' } })).toBe('11 December 2026');
    expect(
      free('{t:title}', { language: 'de', t: (key, params) => translate('de', key, params) }),
    ).toBe('Urkunde');
    expect(free('{t:entrant}')).toBe('Driver');
    const team = { ...certificate, team: true, drivers: ['Anna', 'Bert'] };
    expect(free('{t:entrant}: {drivers|comma}', { certificate: team })).toBe('Team: Anna, Bert');
    expect(free('{drivers}', { certificate: team })).toBe('Anna · Bert');
  });

  it('leave out a line that names only what the certificate lacks', () => {
    expect(free('{name}\n{drivers}\n{car}')).toBe('Anna Berg\nPorsche 917K · 1:32');
    expect(free('{drivers}')).toBe('');
  });

  it("give a signature its caption, the signature's if it names none", () => {
    expect(fieldText(text('signature', { text: '{t:date}' }), data)).toBe('Date');
    expect(fieldText(text('signature'), data)).toBe('Race control');
  });
});

describe('placeholders in their formats', () => {
  const free = (value: string, over: Partial<DesignData> = {}) =>
    fieldText(text('text', { text: value }), { ...data, ...over });

  it('give the number of the place alone', () => {
    expect(free('{place|number}')).toBe('2');
    expect(
      free('{place|number}', { language: 'de', t: (key, params) => translate('de', key, params) }),
    ).toBe('2');
  });

  it('join where and when by a dot, and the event and the run', () => {
    expect(free('{location_date|dot}')).toBe('Home track · 11 December 2026');
    expect(free('{location_date|dot}', { texts: { ...texts, date: '' } })).toBe('Home track');
    expect(free('{event_run}')).toBe('Club race December · Final');
    expect(free('{event_run|slash}')).toBe('Club race December / Final');
    expect(free('{event_run|dash}')).toBe('Club race December — Final');
    expect(free('{event_run|slash}', { texts: { ...texts, event: '' } })).toBe('Final');
    expect(free('{event_run}', { subtitle: '' })).toBe('Club race December');
    expect(free('{event_run}', { subtitle: '', texts: { ...texts, event: '' } })).toBe('');
  });
});

describe('turns, shadows and boxes', () => {
  it('turn a field about its middle', () => {
    expect(rotateStyle(text('name', { rotate: 5 }))).toBe('transform: rotate(5deg);');
    expect(rotateStyle(text('name', { rotate: 0 }))).toBe('');
    expect(rotateStyle(text('name'))).toBe('');
  });

  it('give a text a sharp shadow in mm', () => {
    expect(
      textStyle(text('name', { shadow: { x: 1.2, y: -0.7, color: '#e3ac3f' } }), detail),
    ).toContain('text-shadow: 1.2mm -0.7mm 0 #e3ac3f;');
    expect(textStyle(text('name'), detail)).not.toContain('text-shadow');
  });

  it('draw a box with its fill, border, corners, slant and padding', () => {
    expect(
      boxStyle({
        fill: '#eef5ff',
        border_color: '#3a8ee6',
        border_width: 0.5,
        border_style: 'dashed',
        radius: 10,
        skew: 14,
        padding_x: 6,
        padding_y: 1.6,
      }),
    ).toBe(
      '--box-fill: #eef5ff; --box-border: 0.5mm dashed #3a8ee6; --box-radius: 10mm; ' +
        '--box-skew: -14deg; padding: 1.6mm 6mm;',
    );
    // A border in the colour given if the box names none; no fill.
    expect(boxStyle({ border_width: 0.3 } as never, '#123456')).toBe(
      '--box-fill: transparent; --box-border: 0.3mm solid #123456; --box-radius: 0mm; ' +
        '--box-skew: 0deg; padding: 0mm 0mm;',
    );
    // What one value of a values block has of its own wins.
    expect(
      boxStyle({ fill: '#ffffff', border_width: 1 } as never, '#000000', {
        fill: '#fff4e0',
        border_color: '#f39c12',
      }),
    ).toContain('--box-fill: #fff4e0; --box-border: 1mm solid #f39c12;');
    expect(boxStyle(undefined)).toBe('');
  });

  it('frame an image: its shape, the image inside its padding, wide enough when slanted', () => {
    const framed = image('driver_photo', {
      width: 37,
      height: 46,
      box: { border_color: '#17202e', border_width: 0.6, skew: 5 },
    });
    const look = imageFrame(framed)!;
    expect(look.shape).toBe('--box-fill: transparent; --box-radius: 0mm; transform: skewX(-5deg);');
    expect(look.border).toBe(
      'border: 0.6mm solid #17202e; border-radius: 0mm; transform: skewX(-5deg);',
    );
    // Half its height times the slant's tangent more on either side.
    expect(look.image).toBe(
      'top: 0mm; left: -2.012mm; width: calc(100% + 4.024mm); height: calc(100% - 0mm); ' +
        'transform: skewX(5deg);',
    );
    const sticker = imageFrame(
      image('logo', { box: { fill: '#ffffff', radius: 4, padding_x: 2.5, padding_y: 2.5 } }),
    )!;
    expect(sticker.image).toBe(
      'top: 2.5mm; left: 2.5mm; width: calc(100% - 5mm); height: calc(100% - 5mm);',
    );
    expect(imageFrame(image('logo'))).toBe(null);
  });

  it('draw a box field with its border, corners and slant', () => {
    const field = {
      kind: 'box',
      ...frame,
      color: '#fff8ec',
      border_color: '#f7931e',
      border_width: 0.8,
      border_style: 'dashed',
      radius: 7,
      skew: 0,
    } as CertificateField;
    expect(shapeStyle(field)).toBe(
      'background-color: #fff8ec; border: 0.8mm dashed #f7931e; border-radius: 7mm;',
    );
    expect(shapeStyle({ ...field, skew: 12, border_width: 0, rotate: 3 } as CertificateField)).toBe(
      'background-color: #fff8ec; border-radius: 7mm; transform: rotate(3deg) skewX(-12deg);',
    );
  });
});

describe('the values in cells', () => {
  const values = (extra: object) => text('values', { layout: 'row', ...extra });
  const shown = [
    { id: 'laps', label: 'Laps', value: '10' },
    { id: 'best', label: 'Best lap', value: '4.100 s' },
  ];

  it('share the row by their weights', () => {
    expect(valueColumns(values({}), shown)).toBe('repeat(2, minmax(0, 1fr))');
    expect(valueColumns(values({ per_value: { best: { weight: 1.2 } } }), shown)).toBe(
      'minmax(0, 1fr) minmax(0, 1.2fr)',
    );
  });

  it('take the look of each value of its own, else the block’s', () => {
    const field = values({
      color: '#22305a',
      label_color: '#555555',
      cell: { fill: '#ffffff', border_color: '#33b679', border_width: 0.6, radius: 6 },
      per_value: {
        best: {
          color: '#000000',
          label_color: '#6a3fb0',
          fill: '#f4effc',
          border_color: '#8e5bd6',
        },
      },
    });
    expect(valueLook(field, 'laps')).toEqual({
      cell: '--box-fill: #ffffff; --box-border: 0.6mm solid #33b679; --box-radius: 6mm; --box-skew: 0deg; padding: 0mm 0mm;',
      value: '',
      label: '',
    });
    expect(valueLook(field, 'best')).toEqual({
      cell: '--box-fill: #f4effc; --box-border: 0.6mm solid #8e5bd6; --box-radius: 6mm; --box-skew: 0deg; padding: 0mm 0mm;',
      value: 'color: #000000;',
      label: 'color: #6a3fb0;',
    });
  });

  it('show each value’s icon, a file of the package', () => {
    const field = values({ per_value: { best: { icon: 'images/sponsor.png' } } });
    expect(valueIcon(field, 'best', detail, origin)).toBe(url('images/sponsor.png'));
    expect(valueIcon(field, 'laps', detail, origin)).toBe(null);
    expect(
      valueIcon(
        values({ per_value: { best: { icon: 'images/gone.svg' } } }),
        'best',
        detail,
        origin,
      ),
    ).toBe(null);
  });
});

describe('a text running out of its field', () => {
  const fits = { field: 85, top: 0, height: 85, width: 567, text: 567 };

  it('is told by its block and its lines, a pixel either way being rounding', () => {
    expect(runsOut(fits)).toBe(false);
    expect(runsOut({ ...fits, height: 86 })).toBe(false);
    expect(runsOut({ ...fits, height: 87 })).toBe(true);
    expect(runsOut({ ...fits, top: -2, height: 89 })).toBe(true);
    expect(runsOut({ ...fits, text: 569 })).toBe(true);
  });
});
