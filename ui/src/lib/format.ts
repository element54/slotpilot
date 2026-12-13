// Formatting of times for the race views. Times use a dot as decimal
// separator in every language, as is usual in racing.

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

/** A moment (a UTC time, or milliseconds since 1970) in the browser's
 * local time, written in the UI language. */
export function formatWhen(when: string | number, language: string): string {
  return new Date(when).toLocaleString(language, {
    dateStyle: 'medium',
    timeStyle: 'short',
  });
}
