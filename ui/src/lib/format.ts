// Formatting of times, dates and numbers, in one place. Times use a dot as
// decimal separator in every language, as is usual in racing; dates and
// other numbers are written in the UI language (`language`), whatever the
// browser speaks.

/** `value` with leading zeros to `length` digits. */
export const pad = (value: number, length = 2) => String(value).padStart(length, '0');

/** A lap time: `4.000` below a minute, `1:04.321` from a minute; `–` if none. */
export function formatLapTime(ms: number | null): string {
  if (ms === null) return '–';
  const minutes = Math.floor(ms / 60_000);
  const seconds = Math.floor((ms % 60_000) / 1_000);
  const millis = pad(ms % 1_000, 3);
  return minutes > 0 ? `${minutes}:${pad(seconds)}.${millis}` : `${seconds}.${millis}`;
}

/** A time in seconds as a lap time: `4.100`, `1:04.321`; `–` if none. */
export function formatSeconds(seconds: number | null): string {
  return formatLapTime(seconds === null ? null : Math.round(seconds * 1_000));
}

/** A spread of lap times (their standard deviation) in seconds: `±0.049`;
 * `–` for none, as for a driver not rated (fewer than five laps counted). */
export function formatSpread(seconds: number | null | undefined): string {
  return seconds === null || seconds === undefined ? '–' : `±${formatSeconds(seconds)}`;
}

/** How long a car stood, in seconds with one decimal: `2.5`. */
export function formatStand(ms: number): string {
  return (Math.round(ms / 100) / 10).toFixed(1);
}

/** The race clock: `02:21.4`, or `1:02:21.4` from an hour. */
export function formatRaceClock(ms: number): string {
  const hours = Math.floor(ms / 3_600_000);
  const minutes = Math.floor((ms % 3_600_000) / 60_000);
  const seconds = Math.floor((ms % 60_000) / 1_000);
  const tenths = Math.floor((ms % 1_000) / 100);
  const clock = `${pad(minutes)}:${pad(seconds)}.${tenths}`;
  return hours > 0 ? `${hours}:${clock}` : clock;
}

/** A clock in whole seconds: `06:12`, or `1:02:21` from an hour. A
 * countdown rounds `up`, so that it reaches `00:00` only at the end. */
export function formatClock(ms: number, round: 'up' | 'down'): string {
  const total = round === 'up' ? Math.ceil(ms / 1_000) : Math.floor(ms / 1_000);
  const hours = Math.floor(total / 3_600);
  const clock = `${pad(Math.floor((total % 3_600) / 60))}:${pad(total % 60)}`;
  return hours > 0 ? `${hours}:${clock}` : clock;
}

/** A countdown in minutes and seconds, short as it fits on a driver's
 * card: `1:05`, `75:00`, rounded up and never below `0:00`. */
export function formatCountdown(ms: number): string {
  const seconds = Math.ceil(Math.max(ms, 0) / 1_000);
  return `${Math.floor(seconds / 60)}:${pad(seconds % 60)}`;
}

/** A moment (a UTC time, or milliseconds since 1970) in the browser's
 * local time, written in the UI language. */
export function formatWhen(when: string | number, language: string): string {
  return new Date(when).toLocaleString(language, {
    dateStyle: 'medium',
    timeStyle: 'short',
  });
}

/** A calendar day, `YYYY-MM-DD`. */
const DAY = /^\d{4}-\d{2}-\d{2}$/;
/** A calendar month, `YYYY-MM`. */
const MONTH = /^\d{4}-\d{2}$/;

/** How `formatDate` writes a day: `medium` (`01.03.2026`, `Mar 1, 2026`),
 * `long` (`1. März 2026`, `March 1, 2026`), `weekday` with the day and
 * month (`So., 1. März`, `Sun, Mar 1`) or `full` with the year too
 * (`So., 1. März 2026`, `Sun, Mar 1, 2026`). */
export type DateStyle = 'medium' | 'long' | 'weekday' | 'full';

const dateOptions: Record<DateStyle, Intl.DateTimeFormatOptions> = {
  medium: { dateStyle: 'medium' },
  long: { dateStyle: 'long' },
  weekday: { weekday: 'short', day: 'numeric', month: 'short' },
  full: { weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' },
};

/** A date in the UI language: a calendar day (`YYYY-MM-DD`, the same day
 * wherever the browser is) or the local day of a moment (a UTC time,
 * milliseconds since 1970 or a `Date`). */
export function formatDate(
  when: string | number | Date,
  language: string,
  style: DateStyle = 'medium',
): string {
  if (typeof when === 'string' && DAY.test(when)) {
    return new Date(`${when}T00:00:00Z`).toLocaleDateString(language, {
      ...dateOptions[style],
      timeZone: 'UTC',
    });
  }
  return new Date(when).toLocaleDateString(language, dateOptions[style]);
}

/** The calendar days `first` to `last` (`YYYY-MM-DD`) in the UI language,
 * without repeating what they share: `01.–24.12.2026`, `Dec 1 – 24, 2026`;
 * a single day as `formatDate` writes it. */
export function formatDays(first: string, last: string, language: string): string {
  const at = (day: string) => new Date(`${day}T00:00:00Z`);
  return new Intl.DateTimeFormat(language, { dateStyle: 'medium', timeZone: 'UTC' }).formatRange(
    at(first),
    at(last),
  );
}

/** A month and its year in the UI language (`März 2026`, `March 2026`;
 * `short`: `Dez. 2026`, `Dec 2026`): a calendar month (`YYYY-MM`) or the
 * local month of a `Date`. */
export function formatMonth(
  month: string | Date,
  language: string,
  length: 'long' | 'short' = 'long',
): string {
  const options: Intl.DateTimeFormatOptions = { month: length, year: 'numeric' };
  if (typeof month === 'string' && MONTH.test(month)) {
    return new Date(`${month}-01T00:00:00Z`).toLocaleDateString(language, {
      ...options,
      timeZone: 'UTC',
    });
  }
  return new Date(month).toLocaleDateString(language, options);
}

/** A number in the UI language's notation (`1.234,5` in German) with
 * `digits` decimals, always shown, or only as many as needed (`upTo`);
 * thousands grouped unless `grouping` is false (times, speeds). */
export function formatNumber(
  value: number,
  language: string,
  digits = 0,
  { upTo = false, grouping = true }: { upTo?: boolean; grouping?: boolean } = {},
): string {
  return new Intl.NumberFormat(language, {
    minimumFractionDigits: upTo ? 0 : digits,
    maximumFractionDigits: digits,
    useGrouping: grouping,
  }).format(value);
}

/** `text` (a time or number written with a dot) with the decimal separator
 * of `language`: `4,100` in German. */
export function localDecimal(text: string, language: string): string {
  const separator =
    new Intl.NumberFormat(language).formatToParts(1.5).find((part) => part.type === 'decimal')
      ?.value ?? '.';
  return text.replace('.', separator);
}

/** A size in the language, in decimal units: bytes below a kilobyte
 * (`0 B`, `512 B`), whole kilobytes below a megabyte (`312 kB`), megabytes
 * with one decimal above (`63,2 MB` in German). Never rounded up into a
 * larger unit than it has. */
export function formatSize(bytes: number, language: string): string {
  if (bytes < 1_000) return `${formatNumber(bytes, language)} B`;
  // 999,500 bytes and more would round to `1000 kB`: say `1.0 MB` instead.
  if (bytes < 999_500) return `${formatNumber(bytes / 1_000, language)} kB`;
  return `${formatNumber(bytes / 1_000_000, language, 1)} MB`;
}
