// The texts of taking over the package of a series that are put together:
// what tells two of a name apart, what is called what, and the values of
// something changed on both sides.

import type {
  MatchKind,
  ResultKind,
  SeriesPackageContent,
  SeriesPackageDifference,
  SeriesPackageField,
  SeriesPackageItem,
  SeriesPackageNote,
  SeriesPackagePreview,
  SeriesPackageSide,
  SeriesPackageTraits,
} from './api';
import { formatDate, formatWhen } from './format';
import { localNumber, type MessageKey, type Translate } from './i18n';
import { withName } from './results';
import { formatScale } from './scale';
import { itemKinds, type Here, type RestGroup, type Sums, type Told } from './seriesPackage';

/** What tells somebody or something from others of the name, in a line. */
export function traitsText(
  t: Translate,
  language: string,
  { short_name, birth_date, maker, model, scale, members }: SeriesPackageTraits,
): string {
  return [
    short_name,
    birth_date && t('clash.born', { date: formatDate(birth_date, language) }),
    [maker, model].filter(Boolean).join(' '),
    scale && formatScale(scale),
    members?.join(', '),
  ]
    .filter(Boolean)
    .join(' · ');
}

/** Somebody or something here, as a choice shows it. */
export interface HereEntry {
  id: number;
  name: string;
  photo: string | null;
  short_name: string;
  /** Of a driver, if known. */
  birth_date?: string | null;
  detail: string;
}

/** Everyone or everything of `kind` here, with what tells them apart. */
export function hereEntries(
  t: Translate,
  language: string,
  here: Here,
  kind: MatchKind,
): HereEntry[] {
  if (kind === 'cars') {
    return here.cars.map(({ id, name, photo, maker, model, scale }) => ({
      id,
      name,
      photo,
      short_name: '',
      detail: traitsText(t, language, {
        maker: maker ?? undefined,
        model: model ?? undefined,
        scale: scale ?? undefined,
      }),
    }));
  }
  if (kind === 'teams') {
    return here.teams.map(({ id, name, short_name, members }) => ({
      id,
      name,
      photo: null,
      short_name,
      detail: traitsText(t, language, {
        short_name,
        members: members.flatMap(
          (member) => here.drivers.find((driver) => driver.id === member)?.name ?? [],
        ),
      }),
    }));
  }
  return here.drivers.map(({ id, name, photo, short_name, birth_date }) => ({
    id,
    name,
    photo,
    short_name,
    birth_date,
    detail: traitsText(t, language, { short_name, birth_date: birth_date ?? undefined }),
  }));
}

/** What the package is, in a line. */
export function contentText(
  t: Translate,
  language: string,
  { created_at, days, driven_days }: SeriesPackageContent,
): string {
  return [
    t('series_package.days', { count: days }),
    t('series_package.days_driven', { count: driven_days }),
    t('series_package.written', { when: formatWhen(created_at, language) }),
  ].join(' · ');
}

/** What becomes new and what changes, in a sentence's parts; empty when
 * nothing does. */
export const sumsText = (t: Translate, { fresh, updated, conflicts }: Sums): string =>
  [
    ...itemKinds.map((kind) => {
      const count = fresh[kind] ?? 0;
      return count > 0 && t(`series_package.new.${kind}`, { count: localNumber(count) });
    }),
    updated > 0 && t('series_package.updated', { count: localNumber(updated) }),
    conflicts > 0 && t('series_package.conflicts', { count: localNumber(conflicts) }),
  ]
    .filter(Boolean)
    .join(', ');

/** What happens to the rest of a kind, e.g. "2 new, 1 changed". */
export const restText = (t: Translate, group: RestGroup): string =>
  (['fresh', 'updated', 'left_out', 'kept', 'unchanged'] as const)
    .flatMap((what) => {
      const count = what === 'left_out' ? group.leftOut : group[what];
      return count > 0 ? [t(`series_package.rest.${what}`, { count: localNumber(count) })] : [];
    })
    .join(', ');

/** What of a run a result is. */
function resultPart(t: Translate, kind: ResultKind, heat: number | undefined): string {
  if (kind === 'heat') return t('results.part.heat', { number: heat ?? '' });
  return kind === 'meeting' ? t('results.part.meeting') : t(`kind.${kind}`);
}

/** What something of a preview is called. */
export function itemName(
  t: Translate,
  preview: Pick<SeriesPackagePreview, 'days'>,
  { kind, item }: Told,
): string {
  if (kind === 'days' && item.name.trim() === '') {
    const number = preview.days.findIndex((day) => day.uuid === item.uuid) + 1;
    return t('series.round_number', { number });
  }
  if (kind === 'results' && item.result_kind) {
    return withName(item.name, resultPart(t, item.result_kind, item.heat), t);
  }
  return item.name;
}

/** When and where a race day or result of a preview was. */
export const itemPlace = (language: string, { date, track }: SeriesPackageItem): string =>
  [date && formatDate(date, language), track].filter(Boolean).join(' · ');

/** What a field is called. */
const fieldKeys: Record<SeriesPackageField, MessageKey> = {
  name: 'driver.name',
  short_name: 'roster.short_name',
  spoken_name: 'driver.spoken_name',
  photo: 'series_package.field.photo',
  melody: 'series_package.field.melody',
  entrants: 'race_day.place.drivers',
  plan: 'race_day.plan',
  kind: 'series.kind',
  points: 'series.points',
  linear: 'series_package.field.linear',
  fastest_lap: 'series.fastest_lap',
  pole: 'series.pole',
  participation: 'series.participation',
  drop_results: 'series.drop_results',
  tie_break: 'series.tie_break',
  closed: 'series.closed',
  date: 'race_day.date',
  track: 'race_day.track',
  cancelled: 'race_day.cancelled',
  driven: 'series_package.field.driven',
  race: 'series.race_result',
  qualifying: 'series.qualifying_result',
  first_name: 'driver.first_name',
  last_name: 'driver.last_name',
  birth_date: 'driver.birth_date',
  guest: 'guest.mark',
  preferred_car: 'series_package.field.preferred_car',
  maker: 'car.maker',
  model: 'car.model',
  scale: 'car.scale',
  class: 'car.class',
  members: 'race_day.place.drivers',
  drivers: 'roster.drivers',
  cars: 'roster.cars',
  teams: 'teams.title',
  certificate: 'results.certificates',
  penalties: 'penalties.title',
  corrections: 'corrections.title',
  standings: 'series_package.field.standings',
  document: 'series_package.field.document',
};

export const fieldText = (t: Translate, field: SeriesPackageField): string => t(fieldKeys[field]);

const lists: readonly SeriesPackageField[] = [
  'entrants',
  'plan',
  'members',
  'penalties',
  'corrections',
];
/** Of a result: somebody in the place of somebody else. */
const others: readonly SeriesPackageField[] = ['drivers', 'cars', 'teams'];
const yesOrNo: readonly SeriesPackageField[] = ['linear', 'closed', 'cancelled', 'guest'];

/** A section of a plan as the service writes it (`race: Sprint`). */
function sectionText(t: Translate, section: string): string {
  const [, kind, profile] = /^(practice|qualifying|race): ?(.*)$/.exec(section) ?? [];
  if (kind === undefined) return section;
  const name = t(`kind.${kind as 'practice' | 'qualifying' | 'race'}`);
  return profile ? `${name} (${profile})` : name;
}

/** The value a field has on one side, for people. */
export function valueText(
  t: Translate,
  language: string,
  difference: SeriesPackageDifference,
  side: SeriesPackageSide,
): string {
  const { field, only_here = [], only_there = [] } = difference;
  const value = difference[side];
  if (others.includes(field)) return (side === 'here' ? only_here : only_there).join(', ');
  if (lists.includes(field)) {
    if (only_here.length + only_there.length === 0) return t('series_package.other_order');
    const own = side === 'here' ? only_here : only_there;
    if (own.length === 0) return '–';
    const names = own.map((each) => (field === 'plan' ? sectionText(t, each) : each)).join(', ');
    return t('series_package.additional', { names });
  }
  if (difference.here === null && difference.there === null) return t('series_package.differs');
  if (value === null || value === '') return '–';
  if (yesOrNo.includes(field))
    return t(value === 'true' ? 'series_package.yes' : 'series_package.no');
  if (field === 'date' || field === 'birth_date') return formatDate(value, language);
  if (field === 'driven') return formatWhen(value, language);
  if (field === 'scale') return formatScale(Number(value));
  if (field === 'kind' && (value === 'drivers' || value === 'teams')) {
    return t(`series.kind.${value}`);
  }
  if (field === 'tie_break' && ['places', 'last_round', 'shared'].includes(value)) {
    return t(`series.tie_break.${value as 'places' | 'last_round' | 'shared'}`);
  }
  return value;
}

/** What of something changes, in a line: a short value as it was and will
 * be, of anything else only what it is. */
export const changesText = (
  t: Translate,
  language: string,
  differences: readonly SeriesPackageDifference[],
): string =>
  differences
    .map((difference) => {
      const { field, here, there } = difference;
      const label = fieldText(t, field);
      const long = lists.includes(field) || field === 'photo' || field === 'melody';
      const unknown = here === null && there === null && !others.includes(field);
      if (long || unknown) return label;
      const [from, to] = (['here', 'there'] as const).map((side) =>
        valueText(t, language, difference, side),
      );
      return `${label}: ${from} → ${to}`;
    })
    .join(', ');

export const noteText = (t: Translate, { what, name, count }: SeriesPackageNote): string =>
  t(`series_package.note.${what}`, { name: name ?? '', count: localNumber(count) });
