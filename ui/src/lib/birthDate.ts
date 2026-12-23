// The birth date fields of the app take a day from 1900 to today, as the
// service does (`BirthDate` in slotpilot-store).

export const EARLIEST_BIRTH_DATE = '1900-01-01';

/** Today where the browser is, the latest birth date a field takes. */
export function latestBirthDate(now: Date = new Date()): string {
  return new Date(now.getTime() - now.getTimezoneOffset() * 60_000).toISOString().slice(0, 10);
}
