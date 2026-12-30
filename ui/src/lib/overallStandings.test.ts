import { describe, expect, it } from 'vitest';
import { translate, type MessageKey, type Params } from './i18n';
import { overallRows } from './overallStandings';
import type { Snapshot } from './protocol';
import { driverRef } from './testDrivers';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);
const [anna, bert] = [driverRef(1, 'Anna'), driverRef(2, 'Bert')];
const track = { lanes: [{ name: null }, { name: 'Outside' }] };
const practice = { ranking: 'best_lap', time_limit_ms: null, standings: [] as object[] };
const rows = (shown: object) => overallRows(shown as unknown as Snapshot, t);

describe('the standings of everyone', () => {
  it('are none where the lanes have everyone', () => {
    expect(rows({ track, practice, qualifying: { plan: null } })).toEqual([]);
  });

  it('are those over all groups of a qualifying, with what was struck', () => {
    const standing = { driver: 2, lane: 1, laps: 6, best_lap_ms: 5_000, laps_deducted: 1 };
    const plan = {
      entrants: [{ driver: bert, team: null, drivers: [] }],
      standings: [{ ...standing, disqualified: false }],
    };
    expect(rows({ track, practice, qualifying: { plan } })).toEqual([
      {
        name: 'Bert',
        lane: 'Outside',
        driving: false,
        laps: 6,
        struck: 1,
        disqualified: false,
        best_lap_ms: 5_000,
      },
    ]);
  });

  it('are those of everyone in practice, with the lane of the best lap', () => {
    const entry = { car: null, team: null, last_lap_ms: null, finished: false };
    const standings = [
      { ...entry, driver: anna, lane: 1, on_lane: null, laps: 7, best_lap_ms: 4_900 },
      { ...entry, driver: bert, lane: 0, on_lane: 0, laps: 0, best_lap_ms: null },
      { ...entry, driver: null, lane: 1, on_lane: 1, laps: 0, best_lap_ms: null },
    ];
    expect(
      rows({ track, practice: { ...practice, standings } }).map((row) => [
        row.name,
        row.lane,
        row.driving,
      ]),
    ).toEqual([
      ['Anna', 'Outside', false],
      ['Bert', null, true],
      ['Outside', null, true],
    ]);
  });
});
