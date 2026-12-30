// Race evenings: a template's sections (practice, qualifying, races, each
// under a race profile) driven one after the other, the plan race control
// and the race views show between them, the overview of an evening with a
// row per driver, and its certificates. The page is
// `src/DayView.svelte`, race control's panel `src/EveningPanel.svelte`,
// the race views' screen `src/views/EveningScreen.svelte`.

import { dayTitle } from './raceDay';
import { shownName } from './driverNames';
import { limits } from './limits';
import type {
  CertificateTexts,
  EveningCell,
  EveningDetail,
  EveningRow,
  EveningSectionStatus,
  EveningTemplateInput,
  SectionKind,
} from './api';
import type { Certificate } from './certificates';
import type { Language, MessageKey, Translate } from './i18n';
import type { Snapshot } from './protocol';
import { formatDate, formatSeconds, localDecimal } from './format';

/** The evening under way as the snapshot carries it. */
export type SnapshotEvening = NonNullable<Snapshot['evening']>;

/** The evening open in `snapshot`; one closed stays in it, `done`, until
 * something else runs. */
export function openEvening(snapshot: Pick<Snapshot, 'evening'> | null): SnapshotEvening | null {
  const evening = snapshot?.evening ?? null;
  return evening?.status === 'done' ? null : evening;
}

/** An evening's sections and where it stands among them. */
type EveningPlan = Pick<SnapshotEvening, 'sections' | 'current' | 'running'>;

/** The most sections an evening may have, as the service allows. */
export const MAX_SECTIONS = limits.evening_sections;

/** What a section is called, e.g. "2. Qualifying · 5 minutes". */
export function sectionTitle(
  section: { kind: SectionKind; profile_name: string; race_profile: string },
  index: number,
  t: Translate,
): string {
  const name = section.profile_name || section.race_profile;
  return t('evening.section_title', {
    number: index + 1,
    kind: t(`kind.${section.kind}`),
    profile: name,
  });
}

/** The line about what comes next, for race control and the race views. */
export function nextSectionText(evening: EveningPlan, t: Translate): string {
  const next = evening.current === null ? undefined : evening.sections[evening.current];
  if (next === undefined || evening.current === null) return t('evening.all_driven');
  return t('evening.next', { section: sectionTitle(next, evening.current, t) });
}

/** The kind of run set up and its race profile; a mini race has none. */
function setUpTitle(
  { kind, race_profile: profile }: Pick<Snapshot, 'kind' | 'race_profile'>,
  t: Translate,
): string {
  return kind === 'mini'
    ? t('kind.mini')
    : t('evening.section_beside', { kind: t(`kind.${kind}`), profile: profile.name });
}

/** What the start begins where the race day is closed already: beside the
 * race day next it does not read as a part of a plan. */
export function startText(snapshot: Pick<Snapshot, 'kind' | 'race_profile'>, t: Translate): string {
  return t('evening.start_begins', { section: setUpTitle(snapshot, t) });
}

/** What the start begins in setup, for the race views (`next`), and that it
 * is not the section next in the plan of the race day open (`beside`,
 * `null` where it is, or without a day): race control may have chosen
 * another kind of run or race profile. */
export function setUpText(
  snapshot: Pick<Snapshot, 'kind' | 'race_profile' | 'evening'>,
  t: Translate,
): { next: string; beside: string | null } {
  const { kind, race_profile: profile } = snapshot;
  const evening = openEvening(snapshot);
  const planned = evening?.sections[evening.current ?? -1];
  if (evening && planned?.kind === kind && planned.race_profile === profile.id) {
    return { next: nextSectionText(evening, t), beside: null };
  }
  const section = setUpTitle(snapshot, t);
  const beside = (current: number) =>
    t('evening.beside_plan', { section: sectionTitle(evening!.sections[current], current, t) });
  return {
    next: t('evening.next', { section }),
    beside:
      evening === null
        ? null
        : evening.current === null
          ? t('evening.all_driven')
          : beside(evening.current),
  };
}

/** What leaving the result of a run leads to while a race day is open: the
 * kind of its section next, or that the day closes; `null` where there is
 * no result to leave, or no day. */
export function dayStep(
  snapshot: Pick<Snapshot, 'state' | 'evening'>,
): SectionKind | 'close' | null {
  const evening = openEvening(snapshot);
  if (snapshot.state !== 'over' || evening === null || evening.running !== null) return null;
  return evening.current === null ? 'close' : evening.sections[evening.current].kind;
}

/** The text of the button that takes `step`. */
export function stepText(step: SectionKind | 'close', t: Translate): string {
  return step === 'close' ? t('evening.finish') : t('evening.go_on', { kind: t(`kind.${step}`) });
}

/** Tells the race page that closed the day by leaving its last result once
 * it is closed, to show the day's page. Every race view stays and shows the
 * day itself (`src/views/ClosedDayScreen.svelte`). */
export class DayEnd {
  #left: number | null = null;

  /** Race control leaves the result `snapshot` shows. */
  leave(snapshot: Pick<Snapshot, 'state' | 'evening'>): void {
    this.#left = dayStep(snapshot) === 'close' ? snapshot.evening!.id : null;
  }

  /** The day closed now, once. */
  follow(snapshot: Pick<Snapshot, 'state' | 'evening'> | null): number | null {
    if (this.#left === null || snapshot === null || dayStep(snapshot) === 'close') return null;
    const id = this.#left;
    this.#left = null;
    return snapshot.evening?.id === id && snapshot.evening.status === 'done' ? id : null;
  }
}

/** A step of the plan as shown. */
export interface PlanStep {
  index: number;
  kind: SectionKind;
  title: string;
  status: EveningSectionStatus;
  /** The section set up next. */
  next: boolean;
  /** The section whose run is under way. */
  running: boolean;
}

/** The evening's sections in order, each with whether it is next. */
export function planOf(evening: EveningPlan, t?: Translate): PlanStep[] {
  return evening.sections.map((section, index) => ({
    index,
    kind: section.kind,
    title: t ? sectionTitle(section, index, t) : '',
    status: section.status,
    next: evening.running === null && evening.current === index,
    running: evening.running === index,
  }));
}

/** The sections not driven (still to drive or skipped), by index. */
export function missingSections(sections: readonly { status: EveningSectionStatus }[]): number[] {
  return sections.flatMap((section, index) => (section.status === 'done' ? [] : [index]));
}

/** Where an evening stands, as far as skipping and repeating need. */
interface Standing {
  current: number | null;
  running: number | null;
}

/** Whether race control may skip section `index`: one still to drive, or
 * the one being repeated; never the one under way. */
export function maySkip(evening: Standing, index: number, status: EveningSectionStatus): boolean {
  if (evening.running === index) return false;
  return status === 'pending' || (status === 'done' && evening.current === index);
}

/** Whether race control may repeat section `index`: one done or skipped,
 * not already the next, and not while a run of the evening is under way. */
export function mayRepeat(evening: Standing, index: number, status: EveningSectionStatus): boolean {
  if (evening.running !== null || evening.current === index) return false;
  return status === 'done' || status === 'skipped';
}

/** A place as written in the overview: "1.", "2.–3." when shared. */
function place(from: number, to: number | null | undefined, t: Translate): string {
  return to === null || to === undefined || to === from
    ? t('evening.place', { place: from })
    : t('evening.place_shared', { from, to });
}

/** A row's place in the final race; "DSQ" when disqualified there. */
export function placeText(row: EveningRow, t: Translate): string {
  if (row.disqualified) return t('evening.disqualified');
  return row.place === null ? '–' : place(row.place, row.place_to, t);
}

/** What a section's column says about a row: a race its place, a
 * qualifying its place and time, a practice the best lap. */
export function cellText(cell: EveningCell | null, kind: SectionKind, t: Translate): string {
  if (cell === null) return '–';
  if (cell.disqualified) return t('evening.disqualified');
  switch (kind) {
    case 'practice':
      return formatSeconds(cell.best_lap_s);
    case 'qualifying':
      return cell.best_lap_s === null
        ? place(cell.place, cell.place_to, t)
        : `${place(cell.place, cell.place_to, t)} · ${formatSeconds(cell.best_lap_s)}`;
    case 'race':
      return place(cell.place, cell.place_to, t);
  }
}

/** Why a template cannot be saved, as the service would answer; `null`
 * when it can. */
export function templateProblem(input: EveningTemplateInput): MessageKey | null {
  if (input.name.trim() === '') return 'api_error.empty_name';
  if (
    input.sections.length === 0 ||
    input.sections.length > MAX_SECTIONS ||
    input.sections.some((section) => section.race_profile === '')
  ) {
    return 'api_error.invalid_evening';
  }
  return null;
}

/** A time on a certificate, with the decimal separator of `language`. */
function certificateTime(seconds: number, language: Language): string {
  return `${localDecimal(formatSeconds(seconds), language)} s`;
}

/** The certificates of an evening: one per row placed in the final race,
 * best first, with the pole (its qualifying time) and the fastest lap of
 * the evening below the place if the row has them. Indices are the rows'. */
export function eveningCertificatesOf(
  detail: Pick<EveningDetail, 'overview'>,
  language: Language,
): Certificate[] {
  const { overview } = detail;
  return overview.rows.flatMap((row, index): Certificate[] => {
    if (row.place === null || row.disqualified) return [];
    const stats: Certificate['stats'] = [];
    const poleTime =
      overview.pole_from === null ? null : (row.cells[overview.pole_from]?.best_lap_s ?? null);
    if (row.pole) {
      stats.push({
        id: 'pole',
        value: poleTime === null ? '✓' : certificateTime(poleTime, language),
      });
    }
    if (row.fastest_lap && row.best_lap_s !== null) {
      stats.push({ id: 'fastest', value: certificateTime(row.best_lap_s, language) });
    }
    return [
      {
        index,
        place: row.place,
        name: shownName(row.competitor),
        drivers: [],
        team: row.competitor.team,
        car: null,
        photoDriver: row.competitor.team ? null : row.competitor.driver,
        photoCar: null,
        stats,
      },
    ];
  });
}

/** The rows ticked when an evening's certificates open: places 1 to 3 of
 * the final race. */
export function eveningPodiumIndices(detail: Pick<EveningDetail, 'overview'>): Set<number> {
  const chosen = new Set<number>();
  detail.overview.rows.forEach((row, index) => {
    if (row.place !== null && row.place <= 3 && !row.disqualified) chosen.add(index);
  });
  return chosen;
}

/** The texts filled in for an evening's certificates: its name as the
 * event, the day planned, else the one it began, and race control under the signature. */
export function eveningTexts(
  detail: Pick<EveningDetail, 'evening'>,
  language: Language,
  t: Translate,
): CertificateTexts {
  const day = detail.evening.day.date ?? detail.evening.started_at;
  return {
    event: dayTitle(detail.evening, t),
    location: '',
    date: day === null ? '' : formatDate(day, language, 'long'),
    signature: t('certificate.signature'),
  };
}
