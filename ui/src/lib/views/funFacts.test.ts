import { describe, expect, it } from 'vitest';
import type { FunFact } from '../api';
import { translate, type Language } from '../i18n';
import { factText, twoLineLength, wholeYears } from './funFacts';

const driver = (id: number, name: string, birth_year?: number) => ({
  id,
  name,
  short_name: name.slice(0, 3).toUpperCase(),
  birth_year,
});
const anna = driver(1, 'Anna');
const ben = driver(2, 'Ben');
const day = '2026-03-01';
const track = { id: 'home', name: 'Home' };

/** `fact` in a language: headline, value, sentence and what else. */
const told = (fact: FunFact, language: Language) => {
  const text = factText(fact, (key, params) => translate(language, key, params), language);
  // Some browsers' data put narrow or no-break spaces into times.
  const plain = (words: string) => words.replace(/[\u00a0\u202f]/g, ' ');
  return [text.title, text.value, text.text, ...(text.more ? [text.more] : [])].map(plain);
};
const de = (fact: FunFact) => told(fact, 'de');
const en = (fact: FunFact) => told(fact, 'en');

/** One of each kind. */
const facts: FunFact[] = [
  {
    kind: 'distance',
    driver: null,
    year: null,
    metres: 1_234_567,
    approximate: true,
    comparison: { place: 'marathon', times: 29 },
    scaled: { scale: 32, metres: 39_506_144, comparison: { place: 'route66', times: 10 } },
  },
  {
    kind: 'milestone',
    of: 'laps',
    driver: anna,
    number: 10_000,
    day: '2026-12-01',
    remaining: 0,
  },
  {
    kind: 'on_this_day',
    day: '2021-12-24',
    years: 5,
    races: 3,
    laps: 1_070,
    winner: anna,
    wins: 2,
    first: true,
  },
  { kind: 'first_race', driver: anna, day: '2021-12-24', years: 5, races: 120 },
  { kind: 'busiest_day', day: '2026-03-01', laps: 1_812 },
  { kind: 'most_starters', day: '2026-03-01', starters: 8 },
  {
    kind: 'winning_streak',
    driver: anna,
    wins: 7,
    first: '2026-03-01',
    last: '2026-04-01',
    running: false,
  },
  { kind: 'most_laps_in_a_day', driver: anna, day: '2026-03-01', laps: 612 },
  {
    kind: 'photo_finish',
    day: '2026-03-01',
    gap_s: 0.012,
    laps: 40,
    first: { driver: anna, team: null },
    second: { driver: null, team: 'Aces' },
  },
  {
    kind: 'rivals',
    first: anna,
    second: ben,
    races: 41,
    first_ahead: 21,
    second_ahead: 20,
    since: '2020-03-01',
  },
  { kind: 'nemesis', winner: anna, other: ben, races: 20, winner_ahead: 16, other_wins: 1 },
  { kind: 'favourite_lane', driver: anna, track: null, lane: 3, percent: 61 },
  { kind: 'most_improved', driver: anna, track, month: '2026-12', before_s: 7, now_s: 6.3 },
  { kind: 'comeback', driver: anna, left: '2020-03-01', back: '2024-02-29', race_days: 1 },
  { kind: 'most_loyal', driver: anna, race_days: 21, of: 31, last_year: true },
  { kind: 'lap_twins', drivers: [anna, ben], track: null, time_s: 6.123 },
  { kind: 'lucky_lane', track, lane: 2, wins: 20, races: 30 },
  { kind: 'driving_time', seconds: 3 * 86_400 + 4 * 3_600 + 59 },
  { kind: 'busiest_time', weekday: 5, percent: 55, hour: 20 },
  { kind: 'scaled_speed', metres_per_s: 2, scale: 32, approximate: false },
  { kind: 'sixty_seconds', laps: 16.4, metres: 172, approximate: false },
  { kind: 'round_lap', number: 100_000, day: '2026-03-01', lane: 3, track: null },
  { kind: 'busiest_minute', at: '2026-03-01T18:01:00Z', laps: 41, lanes: 4 },
  { kind: 'most_driven_lane', track: null, lane: 1, laps: 70_000, percent: 31 },
  { kind: 'longest_drive', day: '2026-03-01', track: null, lane: 3, minutes: 52, laps: 470 },
  { kind: 'catch_up', who: { driver: anna, team: null }, day, heat: false, from: 6, to: 1 },
  { kind: 'lead_changes', day, heat: true, changes: 14, starters: 4 },
  { kind: 'start_to_finish', driver: anna, wins: 9 },
  { kind: 'fastest_reaction', driver: anna, day, track: null, time_s: 0.312 },
  { kind: 'chaos_record', day, heat: false, pauses: 11, chaos: 9 },
  { kind: 'undisturbed_race', day, heat: false, seconds: 1_859 },
  {
    kind: 'fastest_pit_stop',
    who: { driver: null, team: 'Rockets' },
    day,
    stood_s: 3.456,
    fuel: 80,
    tires: true,
  },
  { kind: 'last_drop', who: { driver: anna, team: null }, day, heat: true, percent: 0.8 },
  { kind: 'rain_king', driver: ben, wins: 4, races: 7 },
];
const of = <K extends FunFact['kind']>(kind: K) =>
  facts.find((fact) => fact.kind === kind) as Extract<FunFact, { kind: K }>;

describe('factText', () => {
  it('has a headline, a value and a sentence of every kind, with nothing left to fill in', () => {
    for (const fact of facts) {
      for (const text of [de(fact), en(fact)]) {
        expect(text.length, fact.kind).toBeGreaterThanOrEqual(3);
        for (const part of text) {
          expect(part, fact.kind).not.toBe('');
          expect(part, fact.kind).not.toMatch(/[{}]|NaN|undefined|null|fun_fact/);
        }
      }
    }
  });

  it('compares a way and tells it at the size of the original', () => {
    expect(en(of('distance'))).toEqual([
      'How far?',
      'about 1,235 km',
      'All cars together have driven this far here. That is about as far as 29 marathons.',
      'At the size of the originals (1:32) it would be 39,506 km, about as far as driving Route 66 from end to end 10 times.',
    ]);
    const short = {
      ...of('distance'),
      driver: anna,
      metres: 41_000,
      approximate: false,
      comparison: { place: 'earth' as const, times: 1 },
      scaled: null,
    };
    expect(de(short).slice(1)).toEqual([
      '41 km',
      'So weit ist Anna hier gefahren. Das ist etwa so weit wie einmal um die Erde.',
    ]);
    const year = { ...short, driver: null, year: 2026, metres: 12_340 };
    expect(de(year).slice(1, 3)).toEqual([
      '12,3 km',
      'So weit sind alle Autos zusammen hier 2026 gefahren. Das ist etwa so weit wie einmal um die Erde.',
    ]);
    expect(de({ ...year, comparison: { place: 'monaco', times: 3.6 } })[2]).toContain(
      '3,6 Runden auf dem Grand-Prix-Kurs von Monaco',
    );
  });

  it('tells milestones reached and soon to come, of drivers and the track', () => {
    const reached = of('milestone');
    expect(de(reached)).toEqual([
      'Meilenstein',
      '10.000 Runden',
      'Anna hat diese Marke am 1. Dezember 2026 erreicht. Glückwunsch!',
    ]);
    const soon = { ...reached, of: 'wins' as const, number: 50, day: null, remaining: 1 };
    expect(en(soon)).toEqual(['Coming soon', '50 wins', 'Anna: only 1 win to go.']);
    const track = { ...soon, of: 'races' as const, driver: null, number: 500, remaining: 3 };
    expect(de(track)).toEqual([
      'Bald ist es so weit',
      '500 Rennen',
      'Nur noch 3 Rennen bis dahin auf dieser Bahn.',
    ]);
    expect(en({ ...track, day: '2026-12-01', remaining: 0 })[2]).toBe(
      'The track reached this mark on December 1, 2026.',
    );
  });

  it('tells who won on this day, or won most', () => {
    expect(de(of('on_this_day'))).toEqual([
      'An diesem Tag',
      'Heute vor 5 Jahren',
      '24. Dezember 2021: 3 Rennen und 1.070 Runden auf dieser Bahn.',
      'Es ist der erste Renntag in den Ergebnissen. Die meisten Siege an dem Tag: Anna, 2 Siege.',
    ]);
    const single = { ...of('on_this_day'), years: 1, races: 1, wins: 1, first: false };
    expect(en(single)).toEqual([
      'On this day',
      'One year ago today',
      'December 24, 2021: 1 race and 1,070 laps on this track.',
      'Anna won.',
    ]);
    expect(en({ ...single, winner: null })).toHaveLength(3);
  });

  it('tells a streak over days, of one day and one still going', () => {
    const streak = of('winning_streak');
    expect(en(streak)[2]).toContain('Anna, from March 1, 2026 to April 1, 2026.');
    expect(en({ ...streak, last: streak.first })[2]).toContain('Anna, all on March 1, 2026.');
    expect(de({ ...streak, running: true })[2]).toContain('seit dem 1. März 2026');
  });

  it('names a team by its name, or nobody in a photo finish', () => {
    expect(en(of('photo_finish')).slice(1, 3)).toEqual([
      '0.012 s',
      'That was all between Anna and Aces on March 1, 2026 after 40 laps.',
    ]);
    const unnamed = { ...of('photo_finish'), first: null, second: null };
    expect(de(unnamed)[2]).toBe(
      'Nur so viel lag am 1. März 2026 nach 40 Runden zwischen den ersten beiden.',
    );
  });

  it('tells namesakes apart by their year of birth', () => {
    const drivers = [driver(1, 'Anna', 1987), driver(2, 'Anna', 2001), ben];
    expect(en({ ...of('lap_twins'), drivers })).toEqual([
      'Lap triplets',
      '6.123 s',
      'Anna (1987), Anna (2001), and Ben have the same best lap, down to the thousandth.',
    ]);
  });

  it('is kind to the one behind', () => {
    expect(en(of('nemesis'))).toEqual([
      'Hard to beat',
      '16 of 20 races',
      'In that many races against each other Anna was ahead of Ben.',
      'Ben knows how to win as well: 1 win so far.',
    ]);
  });

  it('counts whole years of a break', () => {
    expect(wholeYears('2020-03-01', '2024-02-29')).toBe(3);
    expect(wholeYears('2020-02-29', '2021-03-01')).toBe(1);
    expect(en(of('comeback')).slice(1)).toEqual([
      'Back after 3 years',
      'Anna was back on the track on February 29, 2024, for the first time since March 1, 2020.',
    ]);
    // 365 days, of a leap year.
    const year = { ...of('comeback'), left: '2024-01-10', back: '2025-01-09', race_days: 2 };
    expect(de(year)[1]).toBe('Nach einem Jahr zurück');
    expect(de(year)[3]).toBe('Ein Renntag seitdem.');
  });

  it('puts the driving time in days and hours', () => {
    expect(de(of('driving_time'))[1]).toBe('3 Tage und 4 Stunden');
    expect(en({ kind: 'driving_time', seconds: 86_400 })[1]).toBe('1 day');
    expect(en({ kind: 'driving_time', seconds: 11 * 3_600 })[1]).toBe('11 hours');
  });

  it('names weekday and hours in the language', () => {
    expect(de(of('busiest_time'))).toEqual([
      'Hochbetrieb',
      'Freitag',
      '55 % aller Runden werden an diesem Wochentag gefahren.',
      'Die belebteste Stunde: 20 Uhr bis 21 Uhr.',
    ]);
    expect(en({ ...of('busiest_time'), hour: 23 })[3]).toBe('The busiest hour: 11 PM to 12 AM.');
    expect(en({ ...of('busiest_time'), hour: null })).toHaveLength(3);
  });

  it('tells the speed at the size of the original', () => {
    // 2 m/s are 7.2 km/h, times 32.
    expect(en(of('scaled_speed')).slice(1)).toEqual([
      '230 km/h',
      'That is how fast the cars would be on average at the size of the originals (1:32).',
    ]);
  });

  it('leaves out the way in a minute if no length is known', () => {
    expect(de(of('sixty_seconds')).slice(1)).toEqual([
      '16,4 Runden',
      'So viel fahren alle Autos zusammen im Schnitt in einer Rennminute: 172 m.',
    ]);
    expect(de({ ...of('sixty_seconds'), metres: null })[2]).not.toContain('172');
    expect(de({ ...of('sixty_seconds'), approximate: true })[2]).toContain('rund 172 m');
  });

  it('names the lane of a round lap and the track if there are several', () => {
    expect(de({ ...of('round_lap'), track })).toEqual([
      'Eine runde Runde',
      'Runde 100.000',
      'Gefahren am 1. März 2026 auf Spur 3.',
      'Bahn: Home',
    ]);
    expect(en({ ...of('round_lap'), lane: null })[2]).toBe('Driven on March 1, 2026.');
  });

  it('tells of races driven with SlotPilot', () => {
    expect(de(of('catch_up'))).toEqual([
      'Aufholjagd',
      'Von 6 auf 1',
      'Anna lag in einem Rennen am 1. März 2026 nach der ersten Runde auf Platz 6 und kam auf Platz 1 ins Ziel.',
    ]);
    expect(en(of('lead_changes')).slice(1)).toEqual([
      '14 lead changes',
      'In a heat on March 1, 2026 with 4 starters. Of all whose course is known, no other has seen more.',
    ]);
    expect(de(of('undisturbed_race'))[1]).toBe('30 Minuten');
    expect(en(of('last_drop')).slice(1)).toEqual([
      '0.8 % left in the tank',
      'With that Anna finished a heat on March 1, 2026. Refuelling hardly gets more precise!',
    ]);
  });

  it('says what a pit stop was for', () => {
    const stop = of('fastest_pit_stop');
    expect(de(stop).slice(1)).toEqual([
      '3.456 s',
      'Rockets am 1. März 2026, mit neuen Reifen und 80 % vom Tank nachgefüllt.',
    ]);
    expect(de({ ...stop, fuel: 0 })[2]).toBe('Rockets am 1. März 2026, mit neuen Reifen.');
    expect(de({ ...stop, tires: false })[2]).not.toContain('Reifen');
  });

  it('knows how wide a value is on two lines', () => {
    // "Nach 6" / "Jahren zurück", rather than "Nach 6 Jahren" / "zurück".
    expect(twoLineLength('Nach 6 Jahren zurück')).toBe(13);
    expect(twoLineLength('812')).toBe(3);
    expect(twoLineLength('3 Tage und 14 Stunden')).toBe(10);
  });
});
