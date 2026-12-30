import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { Api, Evening } from './lib/api';
import DayForm from './DayForm.svelte';
import { translate, type Translate } from './lib/i18n';

const t: Translate = (key, params) => translate('en', key, params);

/** The options of the track, the chosen one marked. */
function tracks(day: Partial<Evening['day']>): string[] {
  const { body } = render(DayForm, {
    props: {
      day: {
        id: 1,
        name: 'Friday',
        // Begun: neither drivers nor a plan to change.
        started_at: '2027-01-08T19:00:00Z',
        day: { date: null, track: null, round: null, entrants: [], plan: [], ...day },
      } as unknown as Evening,
      api: {} as Api,
      series: [],
      templates: [],
      races: [],
      tracks: [{ id: 'club', name: 'Club' }],
      change: async () => true,
      failed: String,
      onback: () => {},
      t,
    },
  });
  const select = /<select[^>]*>([\s\S]*?)<\/select>/.exec(body)?.[1] ?? '';
  return [...select.matchAll(/<option([^>]*)>([\s\S]*?)<\/option>/g)].map(
    ([, attributes, text]) =>
      text.replace(/<!--.*?-->/g, '').trim() + (/selected/.test(attributes) ? ' *' : ''),
  );
}

describe('the track in the form of a race day', () => {
  it('has the one of another installation, chosen, beside those here', () => {
    expect(tracks({ foreign_track: { uuid: 'u-1', name: 'Slot Friends' } })).toEqual([
      t('race_day.any_track'),
      'Club',
      `${t('race_day.foreign_track', { name: 'Slot Friends' })} *`,
    ]);
  });

  it('offers no other where the day is on one of here', () => {
    expect(tracks({ track: 'club' })).toEqual([t('race_day.any_track'), 'Club *']);
  });
});
