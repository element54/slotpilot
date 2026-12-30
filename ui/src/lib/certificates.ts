// Certificates of a saved result: one A4 page per driver or team, in one
// of five designs built in or a design of one's own. This module turns a
// result into what the designs print and tells which designs the print
// view offers; the designs are in `src/certificates/`, the print view is
// `src/CertificatePrint.svelte`.

import { shownName } from './driverNames';
import { lapsWithMetreLap, resultMetreLapDigits } from './metreLaps';
import type {
  CertificateDesignSummary,
  CertificatePage,
  CertificateTexts,
  RaceResult,
  ResultEntry,
  SavedResult,
  SeriesDetail,
} from './api';
import { pageSize, type PageSize } from './certificateDesign/validate';
import type { CertificateValue } from './certificateDesign/vocabulary';
import type { Language, Translate } from './i18n';
import { laneNumber } from './lanes';
import { formatDate, formatNumber, formatSeconds, localDecimal } from './format';
import { raceProfileName, resultTitle } from './results';
import { localDay } from './statistics';
import { entryOrLane } from './teams';

/** A design built into the UI, by its name as the certificate settings
 * keep it; a design of one's own is named by its id instead. */
export type BuiltinCertificateDesign = 'classic' | 'motorsport' | 'minimal' | 'retro' | 'kids';

/** Every design, in the order the print view offers them. */
export const designs: readonly BuiltinCertificateDesign[] = [
  'classic',
  'motorsport',
  'minimal',
  'retro',
  'kids',
];

/** Whether `design` (as the certificate settings give it) names a design
 * built in, not one of one's own. */
export function isBuiltinDesign(design: string): design is BuiltinCertificateDesign {
  return designs.some((name) => name === design);
}

/** A design the print view offers: one built in (always upright), or one
 * of one's own by its id. */
export type DesignChoice =
  { kind: 'builtin'; id: BuiltinCertificateDesign; page: 'portrait' } | OwnDesignChoice;

/** A design of one's own the print view offers. */
export interface OwnDesignChoice {
  kind: 'own';
  id: string;
  name: string;
  page: CertificatePage;
}

/** The designs to offer: those built in, in their order, then the designs
 * of one's own by name (then id); a design with a problem is left out. */
export function designChoices(
  builtin: readonly BuiltinCertificateDesign[],
  own: readonly CertificateDesignSummary[],
  language: Language,
): DesignChoice[] {
  const collator = new Intl.Collator(language, { sensitivity: 'base' });
  const usable = own
    .filter((design) => design.problem === undefined || design.problem === null)
    .map(({ id, name, page }): OwnDesignChoice => ({
      kind: 'own',
      id,
      name,
      page: page ?? 'portrait',
    }))
    .sort((a, b) => collator.compare(a.name, b.name) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  return [
    ...builtin.map((id): DesignChoice => ({ kind: 'builtin', id, page: 'portrait' })),
    ...usable,
  ];
}

/** The design to show first: `setting` (the design chosen last) if it is
 * offered, else the classic one, e.g. for a design of one's own that is
 * gone. */
export function chosenDesign(setting: string, choices: readonly DesignChoice[]): string {
  return choices.some((choice) => choice.id === setting) ? setting : 'classic';
}

/** The orientation of the page `design` prints on: upright unless it is a
 * design of one's own on its side. */
export function pageOf(design: string, choices: readonly DesignChoice[]): CertificatePage {
  return choices.find((choice) => choice.id === design)?.page ?? 'portrait';
}

/** The page rule while the certificates are shown: A4 in the design's
 * orientation, without margins. */
export function pageCss(page: CertificatePage): string {
  return `@page { size: A4 ${page}; margin: 0; }`;
}

/** The size in mm of a design's small preview: its page at a sixth. */
export function previewSize(page: CertificatePage): PageSize {
  const { width, height } = pageSize(page);
  return { width: width / 6, height: height / 6 };
}

/** CSS pixels per millimetre. */
const PX_PER_MM = 96 / 25.4;

/** How large a page is shown on the screen with `room` pixels beside it:
 * whole (1), or as much smaller as makes it fit; whole while the room is
 * not known (0). */
export function sheetScale({ width }: PageSize, room: number): number {
  return room > 0 ? Math.min(1, room / (width * PX_PER_MM)) : 1;
}

/** A value printed on a certificate, e.g. the laps. */
export interface Stat {
  id: CertificateValue;
  value: string;
}

/** What a certificate says about one entry. */
export interface Certificate {
  /** The entry's index in the result. */
  index: number;
  place: number;
  /** The driver's or team's name; a placeholder for an empty lane. */
  name: string;
  /** For a team: the names of its drivers, else empty. */
  drivers: string[];
  team: boolean;
  /** The car, with its scale if known, e.g. "Porsche 917K · 1:32". */
  car: string | null;
  /** The driver whose photo the design may show: never for a team. */
  photoDriver: number | null;
  /** The car whose image the design may show. */
  photoCar: number | null;
  stats: Stat[];
}

/** The place as written in `language`, e.g. "1." or "1st", split into
 * the number and what follows it, so designs can set them apart. */
export function ordinal(place: number, language: Language, t: Translate): [string, string] {
  const category = new Intl.PluralRules(language, { type: 'ordinal' }).select(place);
  const form = category === 'one' || category === 'two' || category === 'few' ? category : 'other';
  const text = t(`certificate.ordinal.${form}`, { place });
  const digits = String(place);
  return text.startsWith(digits) ? [digits, text.slice(digits.length)] : [text, ''];
}

/** The values a certificate shows for `entry`, as fit the kind of run:
 * races show laps, total time, best lap and lane (the overall result of a
 * race in heats the heats driven instead of a lane); qualifying and
 * practice their best lap, laps and lane. Values the entry lacks are left
 * out. A metre lap stands behind the laps, filled up to
 * `metreDigits` digits. */
export function statsOf(
  entry: ResultEntry,
  result: Pick<RaceResult, 'kind'>,
  language: Language,
  metreDigits = 1,
): Stat[] {
  const stats: Stat[] = [];
  const laps: Stat = {
    id: 'laps',
    value: lapsWithMetreLap(entry.laps, entry.metre_lap, metreDigits),
  };
  const best: Stat | null =
    entry.best_lap_s === null
      ? null
      : { id: 'best', value: `${localDecimal(formatSeconds(entry.best_lap_s), language)} s` };
  const lane: Stat | null = entry.lane === null ? null : { id: 'lane', value: String(entry.lane) };
  if (result.kind === 'practice' || result.kind === 'qualifying') {
    if (best) stats.push(best);
    if (entry.laps > 0) stats.push(laps);
    if (lane) stats.push(lane);
    return stats;
  }
  stats.push(laps);
  if (entry.time_s !== null) {
    stats.push({ id: 'time', value: localDecimal(formatSeconds(entry.time_s), language) });
  }
  if (best) stats.push(best);
  if (lane) stats.push(lane);
  else if (entry.heats !== null && entry.heats !== undefined) {
    stats.push({ id: 'heats', value: String(entry.heats) });
  }
  return stats;
}

/** The car of `entry` with its scale, if it had a car. */
function carOf(entry: ResultEntry): string | null {
  if (!entry.car) return null;
  return entry.scale ? `${entry.car.name} · 1:${entry.scale}` : entry.car.name;
}

/** The certificates of every entry of `result`, best first; `imported`
 * says that a data import brought it, whose unknown drivers are called so. */
export function certificatesOf(
  result: RaceResult,
  language: Language,
  t: Translate,
  imported = false,
): Certificate[] {
  const metreDigits = resultMetreLapDigits(result);
  return result.entries.map((entry, index) => {
    const team = entry.team !== undefined && entry.team !== null;
    return {
      index,
      // A shared place of a tournament bracket as its best.
      place: entry.shared_place?.from ?? entry.position,
      name: entryOrLane(entry, laneNumber(t, entry.lane ?? 0), imported, t),
      drivers: team ? (entry.drivers ?? []).map(shownName) : [],
      team,
      car: carOf(entry),
      photoDriver: team ? null : (entry.driver?.id ?? null),
      photoCar: entry.car?.id ?? null,
      stats: statsOf(entry, result, language, metreDigits),
    };
  });
}

/** The certificates of a series' table, best first: the place, the
 * points, the wins and the rounds driven of each row. Indices are the
 * rows'. */
export function seriesCertificatesOf(
  detail: Pick<SeriesDetail, 'series' | 'table'>,
  language: Language,
): Certificate[] {
  const team = detail.series.kind === 'teams';
  const count = (value: number) => formatNumber(value, language, 3, { upTo: true });
  return detail.table.rows.map((row, index) => ({
    index,
    place: row.place,
    name: shownName(row.competitor),
    drivers: [],
    team,
    car: null,
    photoDriver: team ? null : row.competitor.id,
    photoCar: null,
    stats: [
      { id: 'points', value: count(row.total) },
      {
        id: 'wins',
        value: count(row.cells.filter((cell) => cell.place === 1 && !cell.disqualified).length),
      },
      {
        id: 'rounds',
        value: count(row.cells.filter((cell) => cell.points !== null && !cell.missed).length),
      },
    ],
  }));
}

/** The rows ticked when a series' certificates open: places 1 to 3. */
export function seriesPodiumIndices(detail: Pick<SeriesDetail, 'table'>): Set<number> {
  const chosen = new Set<number>();
  detail.table.rows.forEach((row, index) => {
    if (row.place <= 3) chosen.add(index);
  });
  return chosen;
}

/** The days of a series driven so far, `YYYY-MM-DD`, the last one last:
 * those with a race that counts, not cancelled. Each by its date planned,
 * or by the day of its race where none was or it was driven before that. */
function daysDriven({ series, results }: Pick<SeriesDetail, 'series' | 'results'>): string[] {
  return series.rounds
    .filter((round) => round.race !== null && !round.cancelled)
    .flatMap((round) => {
      const race = results.find((result) => result.id === round.race);
      const days = [round.date, race ? localDay(race.started_at) : null];
      return days
        .filter((day) => day !== null)
        .sort()
        .slice(0, 1);
    })
    .sort();
}

/** The texts filled in for a series' certificates: its name as the event,
 * the last day driven (none before the first), and race control under the
 * signature; the place is left to fill in, since rounds may be on several
 * tracks. */
export function seriesTexts(
  detail: Pick<SeriesDetail, 'series' | 'results'>,
  language: Language,
  t: Translate,
): CertificateTexts {
  const last = daysDriven(detail).at(-1);
  return {
    event: detail.series.name,
    location: '',
    date: last === undefined ? '' : formatDate(last, language, 'long'),
    signature: t('certificate.signature'),
  };
}

/** Where the images of certificates are served. */
export const driverPhotoUrl = (id: number) => `/api/drivers/${id}/photo`;
export const carImageUrl = (id: number) => `/api/cars/${id}/photo`;
export const trackLogoUrl = (id: string) => `/api/tracks/${encodeURIComponent(id)}/logo`;

/** The images the certificates may show, each once: the `logos` (see
 * `certificateLogos` in `printLogo.ts`; the chain of every design offered,
 * as a design of one's own may have its own logo), the photos of the drivers and the images
 * of the cars; which of them exist (still) only loading them tells. */
export function imagesOf(
  certificates: readonly Certificate[],
  ...logos: (string | null)[]
): string[] {
  const images = new Set(logos.filter((logo) => logo !== null));
  for (const { photoDriver, photoCar } of certificates) {
    if (photoDriver !== null) images.add(driverPhotoUrl(photoDriver));
    if (photoCar !== null) images.add(carImageUrl(photoCar));
  }
  return [...images];
}

/** Where to load the image at `address` from past the browser's cache,
 * which would keep an image replaced since: with `stamp` as its version.
 * An address that carries a version already (the logo for printouts, the
 * chosen track profile's logo) changes with the image and is taken as it
 * is. */
export function freshImageUrl(address: string, stamp: number): string {
  return address.includes('?') ? address : `${address}?v=${stamp}`;
}

/** The entries chosen when the print view opens: places 1 to 3 (1 to 4
 * of a tournament bracket, with its match for third place), unless
 * disqualified. */
export function preselected(
  result: Pick<RaceResult, 'entries'> & Partial<Pick<RaceResult, 'ranking'>>,
): Set<number> {
  const last = result.ranking === 'bracket' ? 4 : 3;
  const chosen = new Set<number>();
  result.entries.forEach((entry, index) => {
    const place = entry.shared_place?.from ?? entry.position;
    if (place <= last && !entry.disqualified) chosen.add(index);
  });
  return chosen;
}

/** The texts filled in from the result: the name race control gave the
 * run (`name`), else the race profile's name (or "Mini race"), as the
 * event, the track profile's name as the place, the day of the run, and
 * race control under the signature. */
export function defaultTexts(
  result: RaceResult,
  language: Language,
  t: Translate,
  name: string | null = null,
): CertificateTexts {
  return {
    event: name || raceProfileName(result, t),
    location: result.track.name,
    date: formatDate(result.started_at, language, 'long'),
    signature: t('certificate.signature'),
  };
}

/** The texts to print: those race control kept with the result, else the
 * ones filled in. */
export function textsOf(saved: SavedResult, language: Language, t: Translate): CertificateTexts {
  return saved.certificate ?? defaultTexts(saved.result, language, t, saved.name);
}

/** What the run was, printed below the event; nothing if it would only
 * repeat the event, as for a mini race. */
export function subtitleOf(result: RaceResult, event: string, t: Translate): string {
  const title = resultTitle(result, t);
  return title === event ? '' : title;
}

/** Place and date in one line, e.g. "Home track, December 11, 2026";
 * either may be empty. */
export function placeAndDate(texts: CertificateTexts, t: Translate): string {
  if (texts.location === '') return texts.date;
  if (texts.date === '') return texts.location;
  return t('certificate.place_date', { location: texts.location, date: texts.date });
}

/** How much to scale a big place number with `digits` digits so it keeps
 * to the space made for one digit and its suffix. */
export function digitScale(digits: number): number {
  if (digits <= 1) return 1;
  if (digits === 2) return 0.7;
  return 0.5;
}

/** The font scale that makes a line of `natural` width fit `available`,
 * at least `min`; 1 if it fits already. */
export function fitScale(natural: number, available: number, min: number): number {
  if (natural <= available || natural <= 0 || available <= 0) return 1;
  return Math.max(min, available / natural);
}
