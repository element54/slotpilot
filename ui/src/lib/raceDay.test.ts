import { describe, expect, it } from 'vitest';
import type { Evening } from './api';
import { translate, type MessageKey, type Params } from './i18n';
import type { Profile, RaceFile } from './profiles';
import {
  beginDay,
  canBegin,
  dayGroups,
  dayProblems,
  daysOf,
  dayTitle,
  dayTrack,
  eveningCaption,
  mayCancel,
  mayReopen,
  nameOfPlan,
  nextDay,
  offProblems,
  otherTrack,
  placeOfRefusal,
  plannedDates,
  planText,
  recurring,
  saveDay,
  titleOf,
  trackChoice,
  trackInput,
  withoutResult,
  type DayCheck,
} from './raceDay';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const race = (id: string, meeting: object | null = null) =>
  ({ id, profile: { name: `The ${id}`, meeting } }) as unknown as Profile<RaceFile>;
const solo = (driver: number) => ({ driver, car: null });
const team = (driver: number) => ({ driver, car: null, team: 4, co_drivers: [] });

const day = (more: Partial<DayCheck> = {}): DayCheck => ({
  entrants: [solo(1), solo(2)],
  plan: [
    { kind: 'qualifying', race_profile: 'sprint' },
    { kind: 'race', race_profile: 'sprint' },
  ],
  races: [race('sprint'), race('heats', { format: 'rotation' })],
  track: 'club',
  tracks: [{ id: 'club', lanes: 2 }],
  series: null,
  ...more,
});

describe('what does not fit before a race day begins', () => {
  const places = (more: Partial<DayCheck>) =>
    dayProblems(day(more), t).map(({ place, blocks }) => [place, blocks]);

  it('is nothing when all is there', () => {
    expect(dayProblems(day(), t)).toEqual([]);
    expect(canBegin(dayProblems(day(), t))).toBe(true);
  });

  it('is nobody there, no plan, no track', () => {
    expect(places({ entrants: [] })).toEqual([['drivers', true]]);
    expect(places({ plan: [] })).toEqual([['plan', true]]);
    expect(places({ track: 'gone' })).toEqual([['track', true]]);
    expect(places({ track: '' })).toEqual([['track', true]]);
    expect(canBegin(dayProblems(day({ plan: [] }), t))).toBe(false);
  });

  it('is a race profile missing or not chosen, said once per section', () => {
    const plan = [
      { kind: 'practice' as const, race_profile: 'gone' },
      { kind: 'race' as const, race_profile: '' },
    ];
    const found = dayProblems(day({ plan }), t);
    expect(found.map((problem) => problem.blocks)).toEqual([true, true]);
    expect(found[0].text).toContain('1.');
    expect(found[0].text).toContain('gone');
    expect(found[1].text).toContain('2.');
  });

  it('is a race without heats with more drivers than lanes, which only warns', () => {
    const entrants = [solo(1), solo(2), solo(3)];
    const found = dayProblems(day({ entrants }), t);
    expect(found.map(({ place, blocks }) => [place, blocks])).toEqual([['plan', false]]);
    expect(found[0].text).toContain('3');
    expect(canBegin(found)).toBe(true);
    const plan = [{ kind: 'race' as const, race_profile: 'heats' }];
    expect(dayProblems(day({ entrants, plan }), t)).toEqual([]);
    // Practice and a qualifying take everyone in turn.
    const turns = [{ kind: 'qualifying' as const, race_profile: 'sprint' }];
    expect(dayProblems(day({ entrants, plan: turns }), t)).toEqual([]);
  });

  it('is who does not fit the series', () => {
    expect(places({ series: 'drivers' })).toEqual([]);
    expect(places({ series: 'drivers', entrants: [solo(1), team(2)] })).toEqual([
      ['drivers', true],
    ]);
    expect(places({ series: 'teams', entrants: [team(2)] })).toEqual([]);
    expect(places({ series: 'teams', entrants: [solo(1)] })).toEqual([['drivers', true]]);
  });

  it('stands where the service refuses it', () => {
    expect(placeOfRefusal('unknown_track')).toBe('track');
    expect(placeOfRefusal('unknown_race_profile')).toBe('plan');
    expect(placeOfRefusal('wrong_entrants')).toBe('drivers');
    expect(placeOfRefusal('evening_open')).toBeNull();
    expect(placeOfRefusal(undefined)).toBeNull();
  });
});

describe('dates at once', () => {
  it('repeat weekly and every two weeks, over months and summer time', () => {
    expect(recurring('2027-03-19', 'weekly', 3)).toEqual([
      '2027-03-19',
      '2027-03-26',
      '2027-04-02',
    ]);
    expect(recurring('2026-12-18', 'fortnightly', 2)).toEqual(['2026-12-18', '2027-01-01']);
  });

  it('repeat monthly on the same weekday, the last one for a fifth', () => {
    // The third Friday.
    expect(recurring('2027-01-15', 'monthly', 3)).toEqual([
      '2027-01-15',
      '2027-02-19',
      '2027-03-19',
    ]);
    // The fifth Friday: the last of each month.
    expect(recurring('2027-01-29', 'monthly', 3)).toEqual([
      '2027-01-29',
      '2027-02-26',
      '2027-03-26',
    ]);
  });

  it('are none without a first date or a count', () => {
    expect(recurring('', 'weekly', 3)).toEqual([]);
    expect(recurring('2027-01-15', 'weekly', 0)).toEqual([]);
  });
});

const evening = (id: number, status: Evening['status'], more: object = {}) =>
  ({
    id,
    status,
    title: `Day ${id}`,
    sections: [],
    ...more,
    day: { date: null, cancelled: status === 'cancelled', round: null, ...(more as any).day },
  }) as unknown as Evening;

describe('the race days', () => {
  it('stand in two lists: to drive, and over', () => {
    const all = [
      evening(1, 'under_way'),
      evening(2, 'planned'),
      evening(3, 'cancelled'),
      evening(4, 'done'),
    ];
    const { ahead, over } = dayGroups(all);
    expect(ahead.map((each) => each.id)).toEqual([1, 2]);
    expect(over.map((each) => each.id)).toEqual([3, 4]);
  });

  it('of a series go by their number', () => {
    const of = (id: number, series: number, number: number) =>
      evening(id, 'planned', { day: { round: { series, number, closed: false } } });
    const all = [of(1, 7, 2), of(2, 8, 1), of(3, 7, 1), evening(4, 'planned')];
    expect(daysOf(all, 7).map((each) => each.id)).toEqual([3, 1]);
  });

  it('may be cancelled before they begin and opened again once done', () => {
    const closed = { day: { round: { series: 7, number: 1, closed: true } } };
    expect(mayCancel(evening(1, 'planned'))).toBe(true);
    expect(mayCancel(evening(1, 'under_way'))).toBe(false);
    expect(mayCancel(evening(1, 'planned', closed))).toBe(false);
    const begun = { started_at: '2026-12-01T18:00:00Z' };
    expect(mayReopen(evening(1, 'done', begun))).toBe(true);
    expect(mayReopen(evening(1, 'done', { ...begun, ...closed }))).toBe(false);
    // Done by a result assigned by hand only: there is nothing to open.
    expect(mayReopen(evening(1, 'done', { started_at: null }))).toBe(false);
    expect(mayReopen(evening(1, 'under_way', begun))).toBe(false);
    // Driven at another club.
    const foreign_track = { uuid: 'u-1', name: 'Club next door' };
    expect(mayReopen(evening(1, 'done', { ...begun, day: { foreign_track } }))).toBe(false);
  });
});

describe('what a race day is called', () => {
  const round = { series: 7, series_name: 'Winter Cup', number: 3 };

  it('is its own name, else its series with its number', () => {
    const day = evening(1, 'planned', { name: '', title: 'Winter Cup 3', day: { round } });
    expect(dayTitle(day, t)).toBe('Winter Cup · Day 3');
    const named = { ...day, name: 'Final', title: 'Final' };
    expect(dayTitle(named, t)).toBe('Final');
    expect(dayTitle(evening(2, 'planned', { name: 'Club', title: 'Club' }), t)).toBe('Club');
  });

  it('is so also where only its title is known', () => {
    const series = { name: 'Winter Cup', number: 3 };
    expect(titleOf('Winter Cup 3', series, t)).toBe('Winter Cup · Day 3');
    expect(titleOf('Final', series, t)).toBe('Final');
    expect(titleOf('Winter Cup 3', null, t)).toBe('Winter Cup 3');
  });
});

describe('the race day under way', () => {
  const series = { series: 7, name: 'Winter Cup', kind: 'drivers', round: 9, round_number: 3 };
  const live = (name: string, more: object = { series }) =>
    ({ name, ...more }) as Parameters<typeof eveningCaption>[0];

  it('is said with its series where its own name does not tell it', () => {
    expect(eveningCaption(live('Final'), t)).toBe('Winter Cup · Day 3');
    expect(eveningCaption(live('Winter Cup 3'), t)).toBe('Race day');
    expect(eveningCaption(live('Club night', {}), t)).toBe('Race day');
  });

  it('says that a run leaves its track', () => {
    const on = (id: string, track: string | null) =>
      ({ track: { id }, evening: { track } }) as unknown as Parameters<typeof otherTrack>[0];
    const names = (id: string) => `The ${id}`;
    expect(otherTrack(on('home', 'away'), names, t)).toContain('The away');
    expect(otherTrack(on('away', 'away'), names, t)).toBeNull();
    expect(otherTrack(on('home', null), names, t)).toBeNull();
    expect(otherTrack({ ...on('home', 'away'), evening: undefined }, names, t)).toBeNull();
  });
});

describe('the day to drive next', () => {
  const on = (id: number, date: string | null, more: object = {}) =>
    evening(id, 'planned', { day: { date, round: null }, ...more });

  it('is today or the next by date, else one missed, else one without a date', () => {
    const days = [on(1, null), on(2, '2027-02-05'), on(3, '2027-01-08'), on(4, '2026-12-11')];
    expect(nextDay(days, '2027-01-08')?.id).toBe(3);
    expect(nextDay(days, '2027-01-09')?.id).toBe(2);
    expect(nextDay(days, '2027-03-01')?.id).toBe(2);
    expect(nextDay(days.slice(0, 1), '2027-03-01')?.id).toBe(1);
  });

  it('is none that is over, cancelled or of a closed series', () => {
    const closed = { day: { date: '2027-01-08', round: { closed: true } } };
    const days = [evening(1, 'done'), evening(2, 'cancelled'), evening(3, 'planned', closed)];
    expect(nextDay(days, '2027-01-08')).toBeNull();
  });
});

describe('a day over without a result', () => {
  it('is one of a series without its race, or one that drove nothing', () => {
    const round = (race: number | null) => ({ day: { round: { race } } });
    expect(withoutResult(evening(1, 'done', round(null)))).toBe(true);
    expect(withoutResult(evening(1, 'done', round(4)))).toBe(false);
    expect(withoutResult(evening(1, 'planned', round(null)))).toBe(false);
    const alone = (status: string) => ({ day: { round: null }, sections: [{ status }] });
    expect(withoutResult(evening(1, 'done', alone('skipped')))).toBe(true);
    expect(withoutResult(evening(1, 'done', alone('done')))).toBe(false);
  });
});

describe('beginning a race day', () => {
  function fake(refused = false) {
    const calls: unknown[][] = [];
    const call =
      (name: string, answer?: unknown) =>
      (...args: unknown[]) => {
        calls.push([name, ...args]);
        return name === 'begin' && refused
          ? Promise.reject(new Error('refused'))
          : Promise.resolve(answer);
      };
    const api = {
      planEvenings: call('plan', [{ id: 9 }]),
      beginEvening: call('begin'),
      deleteEvening: call('delete'),
    };
    return { api: api as unknown as Parameters<typeof beginDay>[0], calls };
  }
  const there = { track: 'club', entrants: [solo(1)], plan: [] };
  const fresh = { name: 'Club night', date: '2027-01-08' };

  it('begins the one planned, or a new one', async () => {
    const { api, calls } = fake();
    await beginDay(api, { id: 5 }, there, fresh);
    await beginDay(api, null, there, fresh);
    expect(calls).toEqual([
      ['begin', 5, there],
      ['plan', null, [{ ...fresh, track: null }]],
      ['begin', 9, there],
    ]);
  });

  it('leaves no new one behind when it is refused', async () => {
    const { api, calls } = fake(true);
    await expect(beginDay(api, null, there, fresh)).rejects.toThrow('refused');
    expect(calls.at(-1)).toEqual(['delete', 9]);
    await expect(beginDay(api, { id: 5 }, there, fresh)).rejects.toThrow('refused');
    expect(calls.at(-1)).toEqual(['begin', 5, there]);
  });

  it('calls a new one by the stored plan it drives', () => {
    const plan = [{ kind: 'race' as const, race_profile: 'sprint' }];
    const stored = [{ id: 1, name: 'Club night', sections: plan }];
    expect(nameOfPlan(plan, stored, t)).toBe('Club night');
    expect(nameOfPlan([], stored, t)).toBe('Race day');
  });
});

describe('a plan in a line', () => {
  it('names each section with its race profile', () => {
    const plan = [
      { kind: 'practice' as const, race_profile: '' },
      { kind: 'race' as const, race_profile: 'sprint' },
    ];
    expect(planText(plan, (id) => (id === 'sprint' ? 'Sprint 20' : id), t)).toBe(
      'Practice · Race (Sprint 20)',
    );
  });
});

describe('dates to plan', () => {
  it('go to the service by date, those without one last', () => {
    const rows = [
      { date: '', name: ' Final ', track: '' },
      { date: '2027-02-05', name: '', track: 'club' },
      { date: '2027-01-08', name: '', track: '' },
    ];
    expect(plannedDates(rows)).toEqual([
      { date: '2027-01-08', name: '', track: null },
      { date: '2027-02-05', name: '', track: 'club' },
      { date: null, name: 'Final', track: null },
    ]);
  });
});

describe('problems of the day under way', () => {
  it('are told in words, none without any', () => {
    expect(offProblems(null, t)).toEqual([]);
    expect(offProblems({ problems: undefined }, t)).toEqual([]);
    const texts = offProblems({ problems: ['wrong_entrants', 'not_assigned'] }, t);
    expect(texts).toHaveLength(2);
    expect(new Set(texts).size).toBe(2);
  });
});

describe('saving the form of a race day', () => {
  function fake() {
    const calls: unknown[][] = [];
    const call =
      (name: string) =>
      (...args: unknown[]) => {
        calls.push([name, ...args]);
        return Promise.resolve();
      };
    const api = {
      planEvenings: call('plan'),
      updateEvening: call('update'),
      setEveningSeries: call('series'),
    };
    return { api: api as unknown as Parameters<typeof saveDay>[0], calls };
  }
  const input = { name: '', date: '2027-01-08', track: null, entrants: null, plan: null };
  const alone = evening(5, 'planned', { title: 'Club night', started_at: null });
  const ofSeries = evening(5, 'planned', {
    started_at: null,
    day: { round: { series: 7, number: 1, closed: false } },
  });

  it('plans a new one, changes one that stays where it is', async () => {
    const { api, calls } = fake();
    await saveDay(api, null, 7, input);
    await saveDay(api, ofSeries, 7, input);
    expect(calls).toEqual([
      ['plan', 7, [input]],
      ['update', 5, input],
    ]);
  });

  it('puts one into a series, whose drivers and plan it then has', async () => {
    const { api, calls } = fake();
    await saveDay(api, alone, 7, input);
    expect(calls).toEqual([['series', 5, 7, input]]);
  });

  it('puts one that began into a series as it is', async () => {
    const { api, calls } = fake();
    const begun = { ...alone, started_at: '2027-01-08T18:00:00Z' };
    const { name, date, track } = input;
    await saveDay(api, begun, 7, { name, date, track });
    expect(calls).toEqual([['series', 5, 7, { name, date, track }]]);
  });

  it('takes one out of its series with all of its own', async () => {
    const { api, calls } = fake();
    const own = { ...input, name: 'Club night', entrants: [], plan: [] };
    await saveDay(api, ofSeries, null, own);
    expect(calls).toEqual([['series', 5, null, own]]);
  });
});

describe('the track of a race day', () => {
  const on = (track: string | null, foreign_track?: { uuid: string; name: string }) =>
    ({ day: { track, foreign_track } }) as unknown as Evening;
  const guests = on(null, { uuid: 'u-1', name: 'Slot Friends' });

  it('is named also where it has no profile here', () => {
    const name = (id: string) => `The ${id}`;
    expect(dayTrack(on('club'), name)).toBe('The club');
    expect(dayTrack(guests, name)).toBe('Slot Friends');
    expect(dayTrack(on(null), name)).toBeNull();
  });

  it('stays as it is unless another is chosen', () => {
    expect(trackInput(trackChoice(guests))).toEqual({ track: null, foreign_track: 'u-1' });
    expect(trackInput(trackChoice(on('club')))).toEqual({ track: 'club', foreign_track: null });
  });

  it('is taken away for good by choosing none', () => {
    expect(trackInput('')).toEqual({ track: null, foreign_track: null });
  });
});
