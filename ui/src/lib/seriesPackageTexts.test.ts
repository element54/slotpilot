import { describe, expect, it } from 'vitest';
import type { SeriesPackageDifference, SeriesPackageField } from './api';
import { translate, type Translate } from './i18n';
import {
  changesText,
  hereEntries,
  itemName,
  restText,
  sumsText,
  traitsText,
  valueText,
} from './seriesPackageTexts';
import { restOf } from './seriesPackage';
import { driverHere, packageItem, packagePreview } from './testSeriesPackage';

const t: Translate = (key, params) => translate('en', key, params);
const de: Translate = (key, params) => translate('de', key, params);

const difference = (
  field: SeriesPackageField,
  here: string | null,
  there: string | null,
  only: Partial<SeriesPackageDifference> = {},
): SeriesPackageDifference => ({ field, here, there, ...only });

describe('texts of a series package', () => {
  it('sum up in a sentence what changes', () => {
    const sums = { fresh: { days: 2, drivers: 3 }, updated: 0, conflicts: 1 };
    expect(sumsText(de, sums)).toBe('2 neue Renntage, 3 neue Fahrer, 1 Konflikt');
    expect(sumsText(t, { fresh: {}, updated: 1, conflicts: 0 })).toBe('1 change');
  });

  it('tell two of a name apart', () => {
    expect(traitsText(t, 'en', { short_name: 'KIM', birth_date: '1987-03-14' })).toBe(
      'KIM · born Mar 14, 1987',
    );
    expect(traitsText(t, 'en', { maker: 'Rapido', model: 'GT3', scale: 32 })).toBe(
      'Rapido GT3 · 1:32',
    );
    expect(traitsText(t, 'en', {})).toBe('');
    const team = { id: 1, name: 'Owls', short_name: 'OWL', spoken_name: null, melody: null };
    const here = {
      drivers: [driverHere(4)],
      cars: [],
      teams: [{ ...team, members: [4, 9], connected: false }],
    };
    expect(hereEntries(t, 'en', here, 'teams')[0].detail).toBe('OWL · Here 4');
  });

  it('name a race day without a name by its number, a result by its part', () => {
    const preview = packagePreview({
      days: [packageItem('d1', 'new'), packageItem('d2', 'new', { name: '' })],
    });
    expect(itemName(t, preview, { kind: 'days', item: preview.days[1] })).toBe('Day 2');
    const heat = packageItem('r', 'new', { name: 'Sprint', result_kind: 'heat', heat: 3 });
    expect(itemName(t, preview, { kind: 'results', item: heat })).toBe('Sprint · Heat 3');
  });

  it('write the values of a conflict for people', () => {
    const value = (of: SeriesPackageDifference, side: 'here' | 'there' = 'here') =>
      valueText(t, 'en', of, side);
    expect(value(difference('birth_date', '1987-03-14', null))).toBe('Mar 14, 1987');
    expect(value(difference('birth_date', '1987-03-14', null), 'there')).toBe('–');
    expect(value(difference('cancelled', 'true', 'false'))).toBe('Yes');
    expect(value(difference('scale', '32', '24'))).toBe('1:32');
    // A name that reads like a value stays one.
    expect(value(difference('name', 'true', 'x'))).toBe('true');
    expect(value(difference('document', null, null))).toBe('differs');
    const who = difference('entrants', null, null, { only_here: ['Kim', 'Tom'] });
    expect(value(who)).toBe('in addition: Kim, Tom');
    expect(value(who, 'there')).toBe('–');
    expect(value(difference('members', null, null))).toBe('another order');
    const other = difference('drivers', null, null, { only_here: ['Kim'], only_there: ['Tom'] });
    expect(value(other)).toBe('Kim');
    expect(value(other, 'there')).toBe('Tom');
    expect(changesText(t, 'en', [other])).toBe('Drivers: Kim → Tom');
    const plan = difference('plan', null, null, { only_there: ['race: Sprint'] });
    expect(value(plan, 'there')).toBe('in addition: Race (Sprint)');
  });

  it('say what changes, short values with both', () => {
    expect(
      changesText(t, 'en', [
        difference('short_name', 'KIM', 'KIX'),
        difference('photo', 'a.jpg', 'photos/b.jpg'),
      ]),
    ).toBe('Short name: KIM → KIX, Picture');
  });

  it('count the rest of a kind', () => {
    const [days] = restOf(
      packagePreview({
        days: [packageItem('a', 'new'), packageItem('b', 'kept'), packageItem('c', 'unchanged')],
      }),
    );
    expect(restText(de, days)).toBe('1 neu, 1 bleibt wie hier, 1 unverändert');
  });
});
