import type { Component } from 'svelte';
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import { translate, type Language, type Translate } from '../../lib/i18n';
import type { Snapshot } from '../../lib/protocol';
import { driverRef } from '../../lib/testDrivers';
import CockpitCards from './CockpitCards.svelte';
import CockpitColumns from './CockpitColumns.svelte';
import LaneBoards from './LaneBoards.svelte';
import LaneCards from './LaneCards.svelte';

/** A race over 200 laps, over after 123 laps and `metre_lap` marks. */
const snapshot = (metre_lap: number | null, marks_per_lap?: number) =>
  ({
    state: 'over',
    kind: 'race',
    mode: { kind: 'laps', laps: 200 },
    elapsed_ms: 24_000,
    track: {
      marks_per_lap,
      lanes: [
        {
          name: null,
          color: 'red',
          driver: driverRef(1, 'Anna'),
          drivers: [],
          team: null,
          car: null,
        },
      ],
    },
    standings: [
      {
        lane: 0,
        laps: 123,
        metre_lap,
        last_lap_ms: 6000,
        best_lap_ms: 5900,
        recent_laps_ms: [6100, 6000],
        gap: null,
        fuel: null,
        penalty_ms: 0,
        laps_deducted: 0,
        disqualified: false,
        finished: false,
        stop_and_go: null,
        next_change: null,
        pit_stops: 0,
        pit_stops_open: null,
      },
    ],
    qualifying: { kind: 'time', duration_ms: 60_000 },
    penalties: [],
    corrections: [],
    meeting: null,
    start_lights: null,
    fuel: false,
    power_cut: [],
  }) as unknown as Snapshot;

function text(block: unknown, shown: Snapshot, language: Language): string {
  const t: Translate = (key, params) => translate(language, key, params);
  const { body } = render(block as Component<Record<string, unknown>>, {
    props: { snapshot: shown, lanes: [0], speed: 'off', ghost: null, t },
  });
  return body
    .replace(/<!--.*?-->/gs, '')
    .replace(/<[^>]*>/g, '')
    .replace(/&nbsp;/g, ' ')
    .replace(/\s+/g, ' ');
}

describe.each([
  ['LaneCards', LaneCards],
  ['CockpitCards', CockpitCards],
  ['CockpitColumns', CockpitColumns],
  ['LaneBoards', LaneBoards],
])('the laps with a metre lap in %s', (_, block) => {
  it.each(['de', 'en'] as const)('stand before the target (%s)', (language) => {
    expect(text(block, snapshot(47, 150), language)).toMatch(/123,047 ?\/ ?200/);
    expect(text(block, snapshot(47, 2_000), language)).toMatch(/123,0047 ?\/ ?200/);
    expect(text(block, snapshot(47), language)).toMatch(/123,47 ?\/ ?200/);
  });

  it('are the laps alone before it is entered', () => {
    expect(text(block, snapshot(null, 150), 'de')).toMatch(/123 ?\/ ?200/);
  });
});
