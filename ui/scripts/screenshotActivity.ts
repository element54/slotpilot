// The invented year of a club for the picture of the statistics' tab
// Activity (`screenshots.ts`): the service would have nothing to tell, as
// laps on the simulator do not count there. Run under plain `node`, which
// strips the types, so nothing here imports from `src/` but types.

import { drivers } from './race.ts';
import type { components } from '../src/lib/api-types.ts';

type Schemas = components['schemas'];
type Distance = Schemas['ActivityDistance'];

/** The evening the picture is taken on, so it is the same each time. */
export const activityEvening = new Date('2026-12-18T20:30:00Z');

/** How long a lap is on average, in millimetres. */
const LAP_MM = 14_220;

const way = (laps: number): Distance => ({
  mm: laps * LAP_MM,
  approximate: false,
  laps_without: 0,
});

const driver = (index: number) => ({
  id: index + 1,
  name: `${drivers[index].first_name} ${drivers[index].last_name}`,
  short_name: drivers[index].short_name,
});

/** The laps of each month of the year in races, practice and free driving. */
const months = [
  [1_240, 610, 180],
  [1_480, 590, 220],
  [1_610, 720, 150],
  [980, 430, 90],
  [1_120, 380, 140],
  [640, 210, 60],
  [0, 160, 40],
  [310, 240, 110],
  [1_390, 560, 170],
  [1_720, 810, 260],
  [1_950, 740, 310],
  [1_180, 520, 190],
];
const course = months.map(([races, training, free], index) => ({
  period: `2026-${String(index + 1).padStart(2, '0')}`,
  races,
  training,
  free,
}));
const laps = months.flat().reduce((sum, each) => sum + each, 0);

const race = (result: number, name: string, started_at: string) => ({
  result,
  kind: 'race' as const,
  mini: false,
  name,
  started_at,
  track: { id: 'club-track', name: 'Club track' },
});

export const activityYear: Schemas['Activity'] = {
  days: { first: '2026-01-01', last: '2026-12-18' },
  totals: { laps, distance: way(laps), races: 86, race_days: 31, drivers: 24 },
  before: {
    days: { first: '2025-01-01', last: '2025-12-18' },
    totals: { laps: 18_930, distance: way(18_930), races: 91, race_days: 29, drivers: 24 },
  },
  course: { unit: 'month', points: course },
  most_laps: [3_412, 3_180, 2_655, 2_047, 1_390, 1_102].map((count, index) => ({
    place: index + 1,
    driver: driver(index),
    laps: count,
    distance: way(count),
  })),
  most_race_days: [
    [2, 29, 78],
    [0, 27, 74],
    [1, 27, 71],
    [3, 19, 52],
    [5, 12, 30],
    [4, 11, 28],
  ].map(([who, race_days, races], index) => ({
    place: index === 2 ? 2 : index + 1,
    driver: driver(who),
    race_days,
    races,
  })),
  winning_streaks: [
    {
      place: 1,
      driver: driver(0),
      streak: {
        wins: 7,
        wins_in_team: 0,
        first: '2026-10-09',
        last: '2026-12-11',
        running: true,
      },
    },
    {
      place: 2,
      driver: driver(1),
      streak: {
        wins: 5,
        wins_in_team: 2,
        first: '2026-02-13',
        last: '2026-03-20',
        running: false,
      },
    },
    {
      place: 3,
      driver: driver(3),
      streak: {
        wins: 3,
        wins_in_team: 0,
        first: '2026-05-08',
        last: '2026-05-22',
        running: false,
      },
    },
  ],
  busiest_day: { day: '2026-11-14', laps: 1_026 },
  most_starters: {
    race: race(2, 'Autumn endurance', '2026-11-14T15:00:00Z'),
    starters: 12,
  },
  closest_finish: {
    race: race(3, 'Club race March', '2026-03-20T19:10:00Z'),
    gap_s: 0.012,
    laps: 40,
    first: { driver: driver(1), team: null },
    second: { driver: driver(0), team: null },
  },
};
