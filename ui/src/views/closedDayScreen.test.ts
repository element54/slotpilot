import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { Api } from '../lib/api';
import { translate, type MessageKey, type Params } from '../lib/i18n';
import type { Snapshot } from '../lib/protocol';
import { driverRef } from '../lib/testDrivers';
import ClosedDayScreen from './ClosedDayScreen.svelte';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const lane = (id: number) => ({
  name: null,
  color: 'red',
  driver: driverRef(id, `Driver No${id}`),
  drivers: [],
  team: null,
  car: null,
});

const screen = (buttons: boolean) =>
  render(ClosedDayScreen, {
    props: {
      api: {} as Api,
      snapshot: {
        kind: 'race',
        state: 'setup',
        race_profile: { id: 'sprint', name: 'Sprint' },
        track: { name: 'Home', lanes: [lane(1), lane(2)] },
        meeting: null,
        qualifying: { lane: null, length: { kind: 'laps', laps: 5 }, run: [] },
        standings: [],
        evening: {
          id: 1,
          name: 'Club night',
          status: 'done',
          date: '2026-12-30',
          track: 'home',
          sections: [],
          current: null,
          running: null,
        },
      } as unknown as Snapshot,
      field: [],
      language: 'en',
      showLogo: false,
      footer: buttons ? createRawSnippet(() => ({ render: () => '<b>Start</b>' })) : undefined,
      t,
    },
  }).body;

describe('a race day closed', () => {
  it('says above race control’s buttons what the start begins and who drives', () => {
    const body = screen(true);
    expect(body).toContain('The start begins: Race · Sprint');
    expect(body).toContain('No1');
    expect(body).toContain('No2');
    expect(body.indexOf('The start begins')).toBeLessThan(body.indexOf('<b>Start</b>'));
  });

  it('says nothing of it on a display without them', () => {
    const body = screen(false);
    expect(body).toContain('Club night');
    expect(body).not.toContain('The start begins');
    expect(body).not.toContain('No1');
  });
});
