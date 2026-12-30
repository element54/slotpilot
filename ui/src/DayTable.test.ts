import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import DayTable from './DayTable.svelte';
import type { Evening } from './lib/api';
import { translate, type Translate } from './lib/i18n';
import type { DayActs } from './lib/raceDay';

const t: Translate = (key, params) => translate('en', key, params);
const nothing = () => {};
const acts: DayActs = {
  drive: nothing,
  reopen: nothing,
  view: nothing,
  edit: nothing,
  cancel: nothing,
  remove: nothing,
};

const day = (id: number, status: Evening['status'], closed = false): Evening => ({
  id,
  name: '',
  title: `Winter Cup ${id}`,
  status,
  started_at: status === 'planned' || status === 'cancelled' ? null : '2027-01-08T18:00:00Z',
  finished_at: status === 'done' ? '2027-01-08T21:00:00Z' : null,
  sections: [],
  current: null,
  running: null,
  series: null,
  day: {
    date: `2027-01-0${id}`,
    track: 'club',
    cancelled: status === 'cancelled',
    entrants: [],
    own_entrants: false,
    plan: [],
    own_plan: false,
    round: {
      round: id,
      series: 1,
      series_name: 'Winter Cup',
      kind: 'drivers',
      closed,
      number: id,
      race: null,
    },
  },
});

/** The texts and labels of the buttons of the table's one row. */
function buttons(row: Evening, { mayEdit = true, busy = false } = {}): string[] {
  const { body } = render(DayTable, {
    props: {
      days: [row],
      acts,
      mayEdit,
      busy,
      trackName: () => 'Club track',
      label: 'Dates',
      empty: '',
      t,
      language: 'en',
    },
  });
  expect(body).toContain('Winter Cup · Day');
  const cell = body.slice(body.indexOf('row-actions'));
  return [...cell.matchAll(/<button([^>]*)>([\s\S]*?)<\/button>/g)].map(([, attributes, inner]) => {
    const text = inner.replace(/<[^>]*>/g, '').trim();
    const label = /aria-label="([^"]*)"/.exec(attributes)?.[1] ?? '';
    return (text || label) + (/\sdisabled/.test(attributes) ? ' (off)' : '');
  });
}

describe('the buttons of a race day', () => {
  const rest = ['Show race day', 'Change race day'];

  it('drive one planned, or cancel it', () => {
    const all = ['Drive', ...rest, 'Cancel race day', 'Delete race day'];
    expect(buttons(day(1, 'planned'))).toEqual(all);
  });

  it('go on with the one under way, while no other begins or opens', () => {
    const busy = { busy: true };
    expect(buttons(day(1, 'under_way'), busy)).toEqual(['Drive', ...rest, 'Delete race day']);
    expect(buttons(day(2, 'planned'), busy)[0]).toBe('Drive (off)');
    expect(buttons(day(3, 'done'), busy)[0]).toBe('Open again (off)');
  });

  it('open one driven again, let one cancelled take place', () => {
    expect(buttons(day(1, 'done'))).toEqual(['Open again', ...rest, 'Delete race day']);
    expect(buttons(day(1, 'cancelled'))).toEqual([...rest, 'Let it take place', 'Delete race day']);
  });

  it('go with a word on a day closed without its race', () => {
    const table = (row: Evening) =>
      render(DayTable, {
        props: {
          days: [row],
          acts,
          mayEdit: true,
          busy: false,
          trackName: () => 'Club track',
          label: 'Dates',
          empty: '',
          t,
          language: 'en',
        },
      }).body;
    expect(table(day(1, 'done'))).toContain(t('race_day.no_result'));
    expect(table(day(1, 'planned'))).not.toContain(t('race_day.no_result'));
  });

  it('only show it in a closed series and to visitors', () => {
    expect(buttons(day(1, 'done', true))).toEqual(['Show race day']);
    expect(buttons(day(1, 'planned'), { mayEdit: false })).toEqual(['Show race day']);
  });
});
