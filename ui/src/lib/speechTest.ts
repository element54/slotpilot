// The test of the speech output on the speech settings page: typical
// announcements, said as the displays say them, with sample drivers.

import { formatNumber } from './format';
import { languages, translate, type Language } from './i18n';
import type { Announcement } from './protocol';
import { spokenText } from './speech';

/** The drivers of the samples, by lane. */
const SAMPLE_DRIVERS = ['Anna', 'Max'];

/** The race events the samples say, in this order. */
const SAMPLE_EVENTS: Announcement[] = [
  { kind: 'race_started' },
  { kind: 'fastest_lap', lane: 0, time_ms: 4_321 },
  { kind: 'lap_completed', lane: 1, lap: 12, time_ms: 4_587 },
  { kind: 'lead_change', lane: 1 },
  { kind: 'fuel_low', lane: 0, percent: 10 },
  { kind: 'final_lap', lane: 1 },
  { kind: 'chaos_called', lane: null },
  { kind: 'finished', lane: 1, position: 1 },
  { kind: 'race_over', winner: 1 },
];

/** The sample announcements as `language` says them; the events in
 * `short` in their short form. */
export function sampleTexts(language: Language, short: readonly string[] = []): string[] {
  const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate(language, key, params);
  return SAMPLE_EVENTS.map((event) =>
    spokenText(
      event,
      (lane) => SAMPLE_DRIVERS[lane] ?? '',
      t,
      language,
      'race',
      short.includes(event.kind),
    ),
  ).filter((text): text is string => text !== null);
}

/** One sample to hear a voice by, in `code`; in English for a language the
 * UI does not have. */
export function trialText(code: string): string {
  const language = (languages as readonly string[]).includes(code) ? (code as Language) : 'en';
  return sampleTexts(language)[1];
}

/** How long the service took to speak, e.g. `1,2 s` in German. */
export function spokenSeconds(ms: number, language: string): string {
  return `${formatNumber(ms / 1_000, language, 1)} s`;
}
