// The page of the saved results alone, with a service in memory: what
// `scripts/results-page.test.ts` clicks through.
import { mount } from 'svelte';
import ResultsPage from '../ResultsPage.svelte';
import { translate } from '../lib/i18n';
import { Address, serviceOf } from './support.svelte';

const entry = (id: number, name: string) => ({
  position: 1,
  lane: 1,
  driver: { id, name, short_name: '' },
  car: null,
  laps: 2,
  time_s: 8.4,
  best_lap_s: 4.1,
  penalty_s: 0,
  finished: true,
  heats: null,
  lap_times_s: [4.3, 4.1],
});
const result = (id: number, name: string, winner: string) => ({
  id,
  run: `run-${id}`,
  name,
  certificate: null,
  data_import: null,
  imported: false,
  own_track: null,
  track_logo: null,
  consistency: [{ race_spread_s: null, stints: [] }],
  evening: null,
  overall: null,
  series: [],
  result: {
    format: 'slotpilot.result',
    version: 1,
    kind: 'race',
    heat: null,
    started_at: '2026-06-13T17:00:00Z',
    ended_at: '2026-06-13T17:01:00Z',
    track: { id: 'club', name: 'Club track' },
    race_profile: { id: 'cup', name: 'Cup' },
    length: { kind: 'laps', laps: 2 },
    entries: [entry(id, winner)],
    events: [],
  },
});

const at = new Address();
mount(ResultsPage, {
  target: document.getElementById('app')!,
  props: {
    api: serviceOf({
      '/api/results': [],
      '/api/results/1': result(1, 'First race', 'Anna'),
      '/api/results/2': result(2, 'Second race', 'Bernd'),
      '/api/series': [],
      '/api/settings/print': { logo: null, track_logo: null },
      '/api/settings/certificates': { design: 'classic' },
      '/api/certificate-designs': [],
    }),
    t: (key, params) => translate('en', key, params),
    language: 'en',
    role: null,
    get editor() {
      return at.place.editor;
    },
    onopen: (editor) => at.go('results', editor),
    onclose: () => at.go('results', null),
    onloginchange: () => {},
  },
});
