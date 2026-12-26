// The texts name the service's limits only through parameters filled from
// the limits file (`limitParams`), never as numbers of their own.

import { describe, expect, it, vi } from 'vitest';
import { apiErrorText } from './api/errorText';
import { ApiError } from './api/errors';
import { connectionSummary } from './devicesPanel';
import { reasonOnlyText } from './extensions';
import { fieldProblem, problemText, type FontField } from './form/described';
import { languages, translate, type Language, type MessageKey, type Params } from './i18n';
import de from './i18n/de';
import en from './i18n/en';
import { limitParams, limits } from './limits';
import { newDeviceForm } from './profiles';
import { RAIN_DRY_FACTOR } from './profiles/raceFuel';

type ApiErrorCode = ConstructorParameters<typeof ApiError>[0];

const MIB = 1024 * 1024;

// Every limit made up, unlike any number in a text and large enough to be
// written with thousands grouped: a text that wrote a limit out, or a
// place that showed a text without its limits, shows the real number.
vi.mock('../../../schemas/slotpilot.limits.json', async (importOriginal) => {
  const real = (await importOriginal<{ default: Record<string, unknown> }>()).default;
  const fake = Object.entries(real).map(([name, value], index) => [
    name,
    typeof value !== 'number'
      ? value
      : name.endsWith('_bytes')
        ? (3_000 + index) * 1024 * 1024
        : 20_000 + 13 * index,
  ]);
  return { default: Object.fromEntries(fake) };
});

const tIn = (language: Language) => (key: MessageKey, params?: Params) =>
  translate(language, key, params);

const shown = (value: number, language: Language) => new Intl.NumberFormat(language).format(value);

describe('the made-up limits', () => {
  it('are the ones the texts get', () => {
    expect(limits.lap_adjustment).toBeGreaterThanOrEqual(20_000);
    expect(limitParams.melody_mb.value).toBe(limits.melody_bytes / MIB);
  });
});

describe('texts with limits', () => {
  // The limits (or sizes in MiB) each refusal names.
  const refusals: [ApiErrorCode, number[]][] = [
    ['invalid_short_name', [limits.short_name_chars]],
    ['melody_too_large', [limits.melody_bytes / MIB]],
    ['too_many_slide_images', [limits.slide_images]],
    [
      'invalid_slideshow',
      [
        limits.slide_seconds_min,
        limits.slide_seconds_max,
        limits.slide_wait_seconds_min,
        limits.slide_wait_seconds_max,
      ],
    ],
    ['invalid_expiry', [limits.token_days]],
    ['invalid_origin', [limits.cors_origins]],
    ['invalid_name', [limits.user_name_chars]],
    ['invalid_evening', [limits.evening_sections]],
    ['invalid_scheme', [limits.series_scheme_places, limits.series_points]],
    ['invalid_series', [limits.series_drop_results]],
    ['invalid_device_name', [limits.device_name_bytes]],
    ['invalid_backup_settings', [limits.auto_backups_kept]],
    ['invalid_signup', [limits.signup_name_chars, limits.signup_spoken_chars]],
    [
      'invalid_wifi',
      [limits.wifi_name_bytes, limits.wifi_password_chars_min, limits.wifi_password_chars],
    ],
    ['invalid_signup_hours', [limits.signup_hours]],
  ];

  it('of refusals come from the limits file, in the notation of the language', () => {
    for (const language of languages) {
      for (const [code, numbers] of refusals) {
        const text = apiErrorText(new ApiError(code), tIn(language));
        for (const number of numbers) {
          expect(text, `${language} ${code}`).toContain(shown(number, language));
        }
        expect(text, `${language} ${code}`).not.toMatch(/\{\w+\}/);
      }
    }
  });

  it('of other places come from the limits file', () => {
    const t = tIn('de');
    const filled: [string, number[]][] = [
      [t('corrections.too_many_laps', limitParams), [limits.lap_adjustment]],
      [t('backup.problem.keep', limitParams), [limits.auto_backups_kept]],
      [t('driver.short_name', limitParams), [limits.short_name_chars]],
      [t('melody.hint', limitParams), [limits.melody_bytes / MIB]],
      [t('slideshow_settings.images_hint', limitParams), [limits.slide_images]],
      [
        t('signup.guest.too_long', limitParams),
        [limits.signup_name_chars, limits.signup_spoken_chars],
      ],
      [
        t('signup.desk.help', limitParams),
        [limits.signups_per_hour, limits.signups_per_device_per_hour],
      ],
      [t('controller_page.name_too_long', limitParams), [limits.device_name_bytes]],
      [
        t('data_import.source.limits', limitParams),
        [limits.import_file_bytes / MIB, limits.import_total_bytes / MIB / 1024],
      ],
      [t('data_import.source.expired', limitParams), [limits.import_upload_hours]],
      [t('themes.editor.fonts_hint', limitParams), [limits.extension_font_bytes / MIB]],
      [reasonOnlyText(t, 'too_many_entries') ?? '', [limits.extension_files]],
      [reasonOnlyText(t, 'unpacked_too_large') ?? '', [limits.extension_unpacked_bytes / MIB]],
      [
        reasonOnlyText(t, 'file_too_large') ?? '',
        [
          limits.extension_font_bytes / MIB,
          limits.extension_image_bytes / MIB,
          limits.extension_text_bytes / MIB,
        ],
      ],
      [reasonOnlyText(t, 'image_too_large') ?? '', [limits.extension_image_edge]],
      [reasonOnlyText(t, 'bad_id') ?? '', [limits.extension_id_chars]],
    ];
    const gpio = connectionSummary(newDeviceForm('pi', 'Pi', 'rpi_gpio'));
    expect(gpio !== null && 'key' in gpio).toBe(true);
    if (gpio !== null && 'key' in gpio) {
      filled.push([t(gpio.key, gpio.params), [limits.rpi_gpio_first, limits.rpi_gpio_last]]);
    }
    const font: FontField = { key: 'font', type: 'font', label: 'Font' };
    const familyProblem = fieldProblem(font, {
      family: 'x'.repeat(limits.font_family_chars + 1),
      file: { saved: '/api/x/club.woff2', change: { kind: 'keep' } },
    });
    expect(familyProblem?.code).toBe('font_family');
    filled.push([problemText(t, 'de', familyProblem!), [limits.font_family_chars]]);
    for (const [text, numbers] of filled) {
      for (const number of numbers) {
        const written = shown(number, 'de');
        expect(text.includes(written) || text.includes(String(number)), text).toBe(true);
      }
      expect(text).not.toMatch(/\{\w+\}/);
    }
  });

  it('take the factor of rain tires as the form checks it', () => {
    expect(translate('en', 'profiles.problem.tire_factor', { ...RAIN_DRY_FACTOR })).toContain(
      `${RAIN_DRY_FACTOR.min} to ${RAIN_DRY_FACTOR.max} times`,
    );
  });
});

describe('no text', () => {
  // Numbers in texts that equal a limit of the service but are something
  // else: percentages, font weights, addresses, other devices' rules, the
  // latency allowed, how long a melody plays, the levels of a tank, points of the built-in schemes, a well-known race.
  const ALLOWED: Partial<Record<MessageKey, number[]>> = {
    'certificate.canvas.help': [10],
    'certificate_designs.editor.background_help': [300],
    'certificate_designs.editor.font_weight_help': [100, 400],
    'certificate_designs.editor.help.scale_by_digits': [50],
    'certificate_designs.editor.help.weight': [400],
    'connector_test.log.fuel': [15],
    'fun_fact.place.le_mans': [24],
    'fun_fact.sixty_seconds.title': [60],
    'melody.hint': [15],
    'melody.team_hint': [15],
    'network_settings.hint': [20],
    'osc_setting.wifi_password.help': [63],
    'osrp_devices.radios_hint': [30],
    'profiles.devices.problem.uid': [16],
    'profiles.devices.warning.usb_box_timing': [30],
    'profiles.gpio_hint': [15],
    'profiles.host_hint': [20],
    'profiles.lights.problem.brightness': [100],
    'profiles.problem.change_rules': [100],
    'profiles.problem.fuel_consumption': [100],
    'profiles.problem.fuel_low': [100],
    'profiles.problem.fuel_refuel': [100],
    'profiles.problem.rain_chance': [100],
    'profiles.problem.style_slow_percent': [100],
    'profiles.problem.tire_wear': [100],
    'profiles.problem.tire_worn_level': [100],
    'series.builtin.club': [10],
    'series.builtin.f1': [10, 15, 25],
    'view.own_sounds_hint': [15],
    'wiring.latency_hint': [200],
    'wiring.latency_over': [200],
  };

  it('writes out a limit of the service', async () => {
    // The real limits, not the made-up ones; small ones (0, 1, 3 …) are
    // too common in texts to tell apart.
    const real = (
      await vi.importActual<{ default: Record<string, unknown> }>(
        '../../../schemas/slotpilot.limits.json',
      )
    ).default;
    const values = new Set<number>();
    for (const [name, value] of Object.entries(real)) {
      if (typeof value !== 'number') continue;
      values.add(value);
      if (name.endsWith('_bytes') && value >= MIB) values.add(value / MIB);
    }
    const found: string[] = [];
    for (const [language, catalog] of [
      ['en', en],
      ['de', de],
    ] as const) {
      for (const [key, message] of Object.entries(catalog)) {
        const texts = typeof message === 'string' ? [message] : [message.one, message.other];
        for (const text of texts) {
          const outside = text.replace(/\{\w+\}/g, ' ');
          for (const [digits] of outside.matchAll(/\d+(?:[.,]\d{3})*/g)) {
            const number = Number(digits.replace(/[.,]/g, ''));
            const allowed = ALLOWED[key as MessageKey] ?? [];
            if (number >= 10 && values.has(number) && !allowed.includes(number)) {
              found.push(`${language} ${key}: ${digits}`);
            }
          }
        }
      }
    }
    expect(found).toEqual([]);
  });
});
