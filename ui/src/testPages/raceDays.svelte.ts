// The page of series and race days alone, with a service of its own in
// memory and the browser's address as the app keeps it: what
// `scripts/race-days-page.test.ts` clicks through.
import { mount } from 'svelte';
import RaceDaysPage from '../RaceDaysPage.svelte';
import { Api } from '../lib/api';
import { translate } from '../lib/i18n';
import { pageUrl, placeFromPath, type Editor, type RaceDayTab } from '../lib/menu';

const day = (id: number, name: string, round: object | null = null) => ({
  id,
  name,
  title: name,
  started_at: '2026-02-14T18:00:00Z',
  finished_at: '2026-02-14T21:00:00Z',
  status: 'done',
  sections: [],
  day: {
    date: '2026-02-14',
    track: null,
    entrants: [],
    plan: [],
    own_entrants: false,
    own_plan: false,
    cancelled: false,
    round,
  },
});
const ofWinterCup = {
  series: 3,
  series_name: 'Winter Cup',
  kind: 'drivers',
  round: 8,
  number: 1,
  race: 41,
};
const days = [day(5, 'Opening night', ofWinterCup), day(6, 'Second night')];

const driver = (id: number, name: string) => ({ id, name, short_name: null });
const dayDetail = (id: number, winner: string) => ({
  evening: days.find((each) => each.id === id),
  track_logo: null,
  overview: {
    sections: [],
    rows: [
      {
        place: 1,
        competitor: { driver: id, name: winner, team: false },
        disqualified: false,
        pole: false,
        fastest_lap: false,
        best_lap_s: 4.2,
        cells: [],
      },
    ],
    final_race: null,
    final_decided: true,
    pole_from: null,
  },
});

const oneSeries = (id: number, name: string) => ({
  id,
  name,
  kind: 'drivers',
  closed: false,
  entrants: [],
  plan: [],
  rounds: [{ id: 8, name: '', date: '2026-02-14', race: 41, qualifying: null, evening: 5 }],
  scheme: { points: [10, 8], pole: 0, fastest_lap: 0, participation: 0 },
  drop_results: 0,
  tie_break: 'places',
});
const series = [oneSeries(3, 'Winter Cup'), oneSeries(4, 'Summer Cup')];
const seriesDetail = (id: number, leader: string) => ({
  series: series.find((each) => each.id === id),
  results: [],
  table: {
    rows: [{ place: 1, competitor: { id, name: leader }, total: 10, cells: [] }],
  },
});

/** What the service answers, by path. */
const answers: Record<string, unknown> = {
  '/api/evenings': days,
  '/api/evenings/5': dayDetail(5, 'Anna'),
  '/api/evenings/6': dayDetail(6, 'Bernd'),
  '/api/series': series,
  '/api/series/3': seriesDetail(3, 'Carla'),
  '/api/series/4': seriesDetail(4, 'Dieter'),
  '/api/evenings/templates': [],
  '/api/series/schemes': { builtin: [], saved: [] },
  '/api/settings/print': { logo: null, track_logo: null },
  '/api/settings/certificates': { design: 'classic' },
  '/api/certificate-designs': [],
};
const api = new Api(async (url) => {
  // Long enough to see what stands there meanwhile.
  await new Promise((done) => setTimeout(done, 30));
  const answer = answers[String(url)];
  if (answer === undefined) console.warn(`not answered: ${String(url)}`);
  return answer === undefined ? new Response('{}', { status: 404 }) : Response.json(answer);
});

const here = () => placeFromPath(location.pathname);
let place = $state.raw(here());
window.addEventListener('popstate', () => (place = here()));
function go(tab: RaceDayTab, editor: Editor | null) {
  history.pushState(null, '', pageUrl('race_days', editor, tab));
  place = here();
}

mount(RaceDaysPage, {
  target: document.getElementById('app')!,
  props: {
    api,
    t: (key, params) => translate('en', key, params),
    language: 'en',
    role: null,
    get tab() {
      return place.tab as RaceDayTab;
    },
    ontab: (tab) => go(tab, null),
    get editor() {
      return place.editor;
    },
    onopen: (editor, tab) => go(tab ?? (place.tab as RaceDayTab), editor),
    onclose: () => go(place.tab as RaceDayTab, null),
    snapshot: null,
    status: null,
    inSetup: true,
    onrace: () => {},
    onloginchange: () => {},
  },
});
