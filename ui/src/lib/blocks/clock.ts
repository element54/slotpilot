// The block `clock`: the race clock, the time left where the session has a
// time limit, else the time driven so far (lib/views/clock.ts, as every
// race view counts it), with what it counts above it and how much of the
// session is done below it; beside its caption the weather, as the TV's
// head shows it (WeatherBanner.svelte: only while it rains or a change
// comes).

import type { FormDescription, FormValues } from '../form/described';
import type { MessageKey } from '../i18n';
import type { Snapshot } from '../protocol';
import { clockText, raceClock } from '../views/clock';
import { isOn, switchSetting } from './settings';

/** The clock's own settings: the caption above it, the bar below it and
 * the weather beside the caption. */
export const clockSettings: FormDescription = [
  switchSetting('caption', 'blocks.clock.caption'),
  switchSetting('progress', 'blocks.clock.progress'),
  switchSetting('weather', 'blocks.clock.weather'),
];

/** What the clock shows. */
export interface ClockFace {
  /** What it counts, `null` when the caption is off. */
  caption: MessageKey | null;
  text: string;
  /** How much of the session is done, 0 to 1; `null` when open-ended or
   * the bar is off. */
  progress: number | null;
  /** Whether the weather shows beside the caption. */
  weather: boolean;
}

/** The clock of `snapshot` with the settings `options`, its race clock at
 * `elapsed` (`raceClock`). */
export function clockFace(
  snapshot: Snapshot,
  options: Readonly<FormValues>,
  elapsed = snapshot.elapsed_ms,
): ClockFace {
  const clock = raceClock(snapshot, elapsed);
  return {
    caption: isOn(options, 'caption')
      ? clock.counts === 'remaining'
        ? 'view.remaining'
        : 'view.elapsed'
      : null,
    text: clockText(clock),
    progress: isOn(options, 'progress') ? clock.progress : null,
    weather: isOn(options, 'weather'),
  };
}
