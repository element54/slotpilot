// How the race views show tires and the weather: a bar like the tank's with
// the type of tires (the type alone for tires without wear), the type red
// while it is wrong for the weather, and a banner while it rains or a
// change comes.

import type { MessageKey, Params } from './i18n';
import type { Snapshot, TireRules, Tires, Weather } from './protocol';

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

/** Whether the run's tires wear; false for tires that only have a type
 * (rain without tire wear), which show as their type alone, without a
 * bar. */
export function tiresWear(rules: TireRules | null | undefined): boolean {
  return rules?.wear !== false;
}

/** Whether tires are the wrong type for the weather: slicks in the rain,
 * rain tires on a dry track. Never without weather (no rain in the run,
 * or tires planned for a heat that starts dry). */
export function wrongTires(tires: Tires, weather: Weather | null | undefined): boolean {
  return weather != null && tires.rain !== weather.rain;
}

/** The weather the tires are judged by: the run's while it runs or is
 * paused; none otherwise, as the weather is dry again once a run is over
 * and the tires shown are those it ended on. */
export function tireWeather(snapshot: Pick<Snapshot, 'state' | 'weather'>): Weather | undefined {
  return snapshot.state === 'running' || snapshot.state === 'paused' ? snapshot.weather : undefined;
}

/** Whether a view that shows the tires only by their type (sport,
 * chronograph, vintage) shows them: while the run has rain, also while
 * dry. */
export function typeShown(
  tires: Tires | null | undefined,
  weather: Weather | null | undefined,
): tires is Tires {
  return tires != null && weather != null;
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
