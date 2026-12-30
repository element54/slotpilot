// The statistics page alone, with a service in memory that takes its time:
// what `scripts/statistics-page.test.ts` leaves while it loads.
import { mount } from 'svelte';
import StatisticsPage from '../StatisticsPage.svelte';
import { translate } from '../lib/i18n';
import { Address, serviceOf } from './support.svelte';

const figures = {
  races: 1,
  races_in_team: 0,
  wins: 1,
  wins_in_team: 0,
  podiums: 1,
  podiums_in_team: 0,
  disqualified: 0,
  laps: 10,
};

const at = new Address();
mount(StatisticsPage, {
  target: document.getElementById('app')!,
  props: {
    api: serviceOf(
      {
        '/api/series': [],
        '/api/statistics': { tracks: [], drivers: [], cars: [], teams: [] },
        '/api/statistics/cars/7': {
          car: { id: 7, name: 'Red Comet' },
          figures,
          best_laps: [],
          laps: [],
          drivers: [],
        },
      },
      500,
    ),
    t: (key, params) => translate('en', key, params),
    language: 'en',
    role: null,
    get editor() {
      return at.place.editor;
    },
    onopen: (editor) => at.go('statistics', editor),
    onclose: () => at.go('statistics', null),
  },
});
