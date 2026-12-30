import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { PodiumPlace, RecentResult } from '../lib/api';
import { translate, type MessageKey, type Params } from '../lib/i18n';
import type { Lane, Snapshot } from '../lib/protocol';
import { driverRef } from '../lib/testDrivers';
import SlideshowScreen from './SlideshowScreen.svelte';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);
const snapshot = { track: { name: 'Home', lanes: [] } } as unknown as Snapshot;

const place = (number: number, more: Partial<PodiumPlace>): PodiumPlace => ({
  place: number,
  name: null,
  driver: null,
  lane: number,
  laps: 10,
  best_lap_s: 4.1,
  ...more,
});

const jonas = (id: number, birth_year: number): Partial<PodiumPlace> => ({
  name: 'Jonas Keller',
  driver: { id, name: 'Jonas Keller', short_name: `JK${id}`, birth_year },
});

const slide = (podium: PodiumPlace[], best_lap: PodiumPlace | null) => {
  const result: RecentResult = {
    id: 1,
    kind: 'race',
    mini: false,
    name: null,
    track: { id: 'home', name: 'Home' },
    race_profile: { id: 'short', name: 'Short' },
    started_at: '2026-12-06T14:00:00Z',
    podium,
    best_lap,
  };
  return render(SlideshowScreen, {
    props: {
      slide: { kind: 'results', results: [result] },
      snapshot,
      language: 'en',
      linkOrigin: 'http://localhost',
      showLogo: false,
      t,
    },
  }).body;
};

describe('the slide of the latest races', () => {
  it('tells drivers of the same name apart, on the podium and at the fastest lap', () => {
    const [first, second] = [place(1, jonas(1, 1987)), place(2, jonas(2, 2001))];
    const body = slide([first, second], second);
    expect(body.match(/Jonas Keller \(1987\)/g)).toHaveLength(1);
    expect(body.match(/Jonas Keller \(2001\)/g)).toHaveLength(2);
  });

  it('names a team by its name and a lane without a driver as unknown', () => {
    const body = slide([place(1, { name: 'Night Owls' }), place(2, {})], null);
    expect(body).toContain('Night Owls');
    expect(body).toContain(t('driver.unknown'));
  });
});

describe('who drives at the start', () => {
  const lane = (id: number | null) =>
    ({
      name: null,
      color: 'red',
      driver: id === null ? null : driverRef(id, `Driver No${id}`),
      drivers: [],
      team: null,
      car: null,
    }) as unknown as Lane;
  const line = (lanes: Lane[], buttons: boolean) =>
    render(SlideshowScreen, {
      props: {
        slide: { kind: 'results', results: [] },
        snapshot: {
          kind: 'race',
          state: 'setup',
          race_profile: { id: 'sprint', name: 'Sprint' },
          track: { name: 'Home', lanes },
          meeting: null,
          qualifying: { lane: null, length: { kind: 'laps', laps: 5 }, run: [] },
          standings: [],
        } as unknown as Snapshot,
        language: 'en',
        linkOrigin: 'http://localhost',
        showLogo: false,
        footer: buttons ? createRawSnippet(() => ({ render: () => '<b>Start</b>' })) : undefined,
        t,
      },
    }).body;

  it('stands below the slide with race control’s buttons only', () => {
    const lanes = [lane(1), lane(null), lane(3)];
    const body = line(lanes, true);
    expect(body).toContain('Next up: Race · Sprint');
    expect(body).toContain('No1');
    expect(body).toContain('No3');
    expect(body.indexOf('Next up')).toBeLessThan(body.indexOf('<b>Start</b>'));
    expect(line(lanes, false)).not.toContain('Next up');
  });

  it('names no lanes while nobody is on one', () => {
    const body = line([lane(null), lane(null)], true);
    expect(body).toContain('Next up: Race · Sprint');
    expect(body).not.toContain(t('evening.lane_free'));
  });
});
