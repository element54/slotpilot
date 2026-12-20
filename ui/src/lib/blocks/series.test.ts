import { describe, expect, it } from 'vitest';
import type { SeriesDetail } from '../api';
import { translate, type MessageKey, type Params } from '../i18n';
import { SERIES_ROWS, seriesLines, seriesTitle, seriesWanted } from './series';
import { lane } from './testing';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const detail = (count: number, kind: 'drivers' | 'teams' = 'drivers') =>
  ({
    series: {
      id: 4,
      name: 'Club cup',
      kind,
      rounds: [
        { id: 10, name: '', date: null },
        { id: 11, name: 'Summer', date: null },
      ],
    },
    table: {
      rows: Array.from({ length: count }, (_, index) => ({
        place: index + 1,
        total: 100 - index,
        cells: [],
        competitor: { id: index + 1, name: `Driver ${index + 1}`, short_name: '' },
      })),
    },
    results: [],
  }) as unknown as SeriesDetail;

describe('the block series', () => {
  it('reads the series the race counts for again when it, its round or the state changes', () => {
    expect(seriesWanted({ state: 'setup' })).toBeNull();
    const wanted = seriesWanted({ state: 'setup', series_choice: { series: 4, round: null } });
    expect(wanted?.id).toBe(4);
    const keys = [
      wanted?.key,
      seriesWanted({ state: 'setup', series_choice: { series: 4, round: 10 } })?.key,
      seriesWanted({ state: 'over', series_choice: { series: 4, round: 10 } })?.key,
      seriesWanted({ state: 'over', series_choice: { series: 5, round: 10 } })?.key,
    ];
    expect(new Set(keys).size).toBe(4);
  });

  it(`shows the table, the best first, at most ${SERIES_ROWS} lines`, () => {
    const lanes = [lane(), lane()];
    expect(seriesLines(detail(3), [0, 1], lanes)).toEqual([
      { id: 1, place: 1, name: 'Driver 1', total: 100, own: false },
      { id: 2, place: 2, name: 'Driver 2', total: 99, own: false },
      { id: 3, place: 3, name: 'Driver 3', total: 98, own: false },
    ]);
    expect(seriesLines(detail(30), [0, 1], lanes)).toHaveLength(SERIES_ROWS);
  });

  it('keeps the drivers of the lanes the display chose among them', () => {
    const lanes = [lane('#e11d48', { driver: { id: 25 } as never }), lane()];
    const lines = seriesLines(detail(30), [0], lanes);
    expect(lines).toHaveLength(SERIES_ROWS);
    expect(lines[SERIES_ROWS - 1]).toMatchObject({ id: 25, place: 25, own: true });
    // All lanes shown: nobody stands out.
    expect(seriesLines(detail(30), [0, 1], lanes).some((line) => line.own)).toBe(false);
  });

  it('keeps the saved team of the lane in a series of teams, not a team with the id of its driver', () => {
    // Driver 2 drives for team 25: team 2 is somebody else's.
    const lanes = [
      lane('#e11d48', { driver: { id: 2 } as never, team: { id: 25 } as never }),
      lane(),
    ];
    const lines = seriesLines(detail(30, 'teams'), [0], lanes);
    expect(lines.filter((line) => line.own).map((line) => line.id)).toEqual([25]);
    // In a series of drivers the driver, not team 25.
    const drivers = seriesLines(detail(30), [0], lanes);
    expect(drivers.filter((line) => line.own).map((line) => line.id)).toEqual([2]);
  });

  it('names the series and the round the race counts for', () => {
    expect(seriesTitle(detail(1), null, t)).toBe('Club cup');
    expect(seriesTitle(detail(1), 10, t)).toBe(
      t('series.round_in', { series: 'Club cup', round: t('series.round_number', { number: 1 }) }),
    );
    expect(seriesTitle(detail(1), 11, t)).toContain('Summer');
  });
});
