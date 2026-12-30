import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import DayView from './DayView.svelte';
import type { Api, EveningDetail, SeriesDetail } from './lib/api';
import { translate, type MessageKey, type Params } from './lib/i18n';
import type { DayActs } from './lib/raceDay';

// The logos' addresses.
vi.stubGlobal('window', { location: { origin: 'http://localhost' } });

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const detail = {
  evening: {
    id: 5,
    name: '',
    title: 'Winter Cup 2',
    started_at: null,
    finished_at: null,
    status: 'done',
    sections: [],
    day: {
      date: '2026-02-14',
      track: null,
      entrants: [],
      plan: [{ kind: 'practice', race_profile: 'sprint' }],
      own_entrants: false,
      own_plan: false,
      cancelled: false,
      round: {
        series: 3,
        series_name: 'Winter Cup',
        kind: 'drivers',
        round: 8,
        number: 2,
        race: 41,
      },
    },
  },
  overview: { sections: [], rows: [], final_race: null, final_decided: true, pole_from: null },
} as unknown as EveningDetail;

const score = { points: 25, bonus: null, place: 1, missed: false, dropped: false };
const series = {
  series: {
    id: 3,
    name: 'Winter Cup',
    kind: 'drivers',
    rounds: [{ id: 8, name: '', date: '2026-02-14', race: 41, qualifying: 40, evening: 5 }],
  },
  results: [],
  table: {
    rows: [{ place: 1, competitor: { id: 1, name: 'Anna' }, total: 25, cells: [score] }],
  },
} as unknown as SeriesDetail;

const html = (props: object) =>
  render(DayView, {
    props: {
      detail,
      series,
      live: null,
      acts: {} as DayActs,
      api: {} as Api,
      mayEdit: false,
      busy: false,
      trackName: String,
      raceName: String,
      printSettings: null,
      onrepeat: () => {},
      oncertificates: () => {},
      onseries: () => {},
      onback: () => {},
      t,
      language: 'en',
      ...props,
    },
  }).body;

describe('the page of a race day', () => {
  it('leads to the results put there by hand, with the table after them', () => {
    const body = html({});
    expect(body).toContain('href="/results/41/view"');
    expect(body).toContain('href="/results/40/view"');
    expect(body).toContain('Anna');
    // What the series plans was not driven.
    expect(body).not.toContain('sprint');
  });

  it('shows the plan of one still to drive', () => {
    const evening = {
      ...detail.evening,
      status: 'planned' as const,
      day: { ...detail.evening.day, round: null },
    };
    const body = html({ detail: { ...detail, evening }, series: null });
    expect(body).toContain('sprint');
    expect(body).not.toContain('/results/');
  });
});
