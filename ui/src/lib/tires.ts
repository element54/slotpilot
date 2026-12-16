// How the race views show tires and the weather: a bar like the tank's with
// the type of tires, and a banner while it rains or a change comes.

import type { MessageKey, Params } from './i18n';
import type { TireRules, Tires, Weather } from './protocol';

/** How tires look: the colour level of their bar (as a tank's) and an
 * optional word for their state. Low from the highest reminder level on,
 * empty once worn. */
export function tireState(
  tires: Tires,
  rules: TireRules | null | undefined,
): { level: 'ok' | 'low' | 'empty'; note: MessageKey | null } {
  const lowFrom = Math.max(0, ...(rules?.reminders ?? []));
  const level = tires.worn ? 'empty' : tires.percent <= lowFrom ? 'low' : 'ok';
  const note: MessageKey | null =
    tires.changing_ms !== null ? 'tires.changing' : tires.worn ? 'tires.worn' : null;
  return { level, note };
}

/** The name of the type of tires. */
export function tireTypeKey(tires: Tires): MessageKey {
  return tires.rain ? 'tires.rain' : 'tires.slick';
}

/** What the weather banner says, or `null` while it is dry and nothing
 * comes: the rain, and a change coming with its seconds. */
export function weatherBanner(
  weather: Weather | undefined,
): { rain: boolean; key: MessageKey; params?: Params } | null {
  if (!weather) return null;
  const coming = weather.coming;
  if (coming !== null) {
    const seconds = Math.ceil(coming.in_ms / 1_000);
    return {
      rain: weather.rain,
      key: coming.rain ? 'weather.rain_in' : 'weather.dry_in',
      params: { seconds },
    };
  }
  return weather.rain ? { rain: true, key: 'weather.rain' } : null;
}
