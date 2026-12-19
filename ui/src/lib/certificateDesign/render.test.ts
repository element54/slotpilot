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
  designFile,
  designFontCss,
  designLogo,
  fieldImage,
  fieldText,
  fieldValues,
  fitOptions,
  fontStack,
  frameStyle,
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
      { id: 'rounds', label: 'Rounds', value: '1' },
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
        'font-weight: 700; font-style: italic; font-size: 36pt; color: #1f2937; text-align: left;',
    );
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
        'color: #000000; text-align: center;',
    );
    expect(frameStyle({ ...text('name'), x: '1;' } as never)).toBe(
      'top: 20mm; width: 100mm; height: 12.5mm;',
    );
  });

  it('shrinks a text down to its smallest size, then wraps it there', () => {
    expect(fitOptions(text('name', { size: 36, min_size: 18 }))).toEqual({ min: 0.5, wrap: 0.5 });
    expect(fitOptions(text('name', { size: 20, min_size: 20 }))).toEqual({ min: 1, wrap: 1 });
  });
});
