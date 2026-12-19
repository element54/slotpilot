// The block `time-of-day`: the time of day on the display's clock, in the
// display's language, as large as its field allows, with the seconds and
// the date above it if wished. The component asks anew when the shown time
// changes (`nextChange`).

import type { FormDescription, FormValues } from '../form/described';
import { formatDate } from '../format';
import type { Language } from '../i18n';
import { isOn, switchSetting } from './settings';

/** The block's own settings: the seconds and the date, both off. */
export const timeOfDaySettings: FormDescription = [
  switchSetting('seconds', 'blocks.time_of_day.seconds', false),
  switchSetting('date', 'blocks.time_of_day.date', false),
];

/** What the block shows. */
export interface TimeOfDay {
  /** The time, with the seconds if wished, as the language writes it. */
  time: string;
  /** The date, `null` unless wished. */
  date: string | null;
}

/** The time of day `now` in `language` with the settings `options`. */
export function timeOfDay(now: Date, language: Language, options: Readonly<FormValues>): TimeOfDay {
  return {
    time: now.toLocaleTimeString(language, {
      hour: '2-digit',
      minute: '2-digit',
      ...(isOn(options, 'seconds', false) ? { second: '2-digit' } : {}),
    }),
    date: isOn(options, 'date', false) ? formatDate(now, language, 'long') : null,
  };
}

/** The milliseconds from `now` to the next second, or with `seconds` off
 * to the next minute, when the time shown changes. */
export function nextChange(now: Date, options: Readonly<FormValues>): number {
  const ms = now.getMilliseconds();
  const step = isOn(options, 'seconds', false) ? 1_000 : 60_000;
  const into = isOn(options, 'seconds', false) ? ms : now.getSeconds() * 1_000 + ms;
  return step - into;
}
