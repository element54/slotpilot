import { describe, expect, it } from 'vitest';
import type { RaceResult } from './api';
import { translate, type Language, type Translate } from './i18n';
import {
  lapsWithMetreLap,
  metreLapDigits,
  metreLapLanes,
  metreLapMarks,
  metreLapProblem,
  metreLapWidth,
  resultMetreLapDigits,
  runMetreLapDigits,
  spokenMetreLap,
} from './metreLaps';

const tIn =
  (language: Language): Translate =>
  (key, params) =>
    translate(language, key, params);
const [de, en] = [tIn('de'), tIn('en')];

describe('the metre lap entry', () => {
  it('asks for every lane with a driver', () => {
    const lanes = [{ driver: { id: 1 } }, { driver: null }, { driver: { id: 3 } }];
    expect(metreLapLanes(lanes)).toEqual([0, 2]);
  });

  it('asks for every lane while none has a driver', () => {
    expect(metreLapLanes([{ driver: null }, { driver: null }])).toEqual([0, 1]);
  });

  it('takes whole numbers from 0, an empty field as 0', () => {
    expect(metreLapMarks(['12', '', ' 7 '], 3)).toEqual([12, null, 7]);
    expect(metreLapMarks(['12'], 3)).toEqual([12, null, null]);
    expect(metreLapMarks(['100000'], 1)).toEqual([100000]);
  });

  it('refuses what is no whole number from 0', () => {
    for (const bad of ['-1', '1.5', 'abc', '1e3']) {
      expect(metreLapMarks([bad], 1), bad).toBeNull();
    }
  });

  it('refuses a mark the track does not have, where the profile says how many a lap has', () => {
    expect(metreLapProblem('119', 120)).toBeNull();
    expect(metreLapProblem('120', 120)).toBe('too_large');
    expect(metreLapProblem('4700', null)).toBeNull();
    expect(metreLapProblem('4700')).toBeNull();
    expect(metreLapProblem('', 1)).toBeNull();
    expect(metreLapProblem('-1', 120)).toBe('invalid');
    expect(metreLapMarks(['119', ''], 2, 120)).toEqual([119, null]);
    expect(metreLapMarks(['0', '120'], 2, 120)).toBeNull();
  });
});

describe('the digits of the metre laps', () => {
  it('are those of the largest mark of the track', () => {
    expect(metreLapDigits(120, [7])).toBe(3);
    expect(metreLapDigits(1_200, [7])).toBe(4);
    // 100 marks are 0 to 99.
    expect(metreLapDigits(100, [7])).toBe(2);
    expect(metreLapDigits(101, [7])).toBe(3);
    expect(metreLapDigits(1, [0])).toBe(1);
  });

  it('do not fill up without the marks per lap', () => {
    for (const none of [null, undefined]) {
      expect(metreLapDigits(none, [7, 47, 1_047, null, undefined])).toBe(1);
      expect(metreLapDigits(none, [])).toBe(1);
    }
  });

  it('need room for the longest mark, filled up or not', () => {
    expect(metreLapWidth(1, [7, 1_047, null])).toBe(4);
    expect(metreLapWidth(3, [7, undefined])).toBe(3);
    expect(metreLapWidth(3, [null, undefined])).toBe(0);
    expect(metreLapWidth(1, [])).toBe(0);
  });

  it('never cut a mark that is larger all the same, as of heats added up', () => {
    expect(metreLapDigits(100, [7, 212])).toBe(3);
  });

  it('are the same in all of a run and of a result', () => {
    const row = (metre_lap: number | null) => ({ metre_lap });
    const run = {
      track: { marks_per_lap: 150 },
      standings: [row(7)],
      podium: null,
      heat_podium: { entries: [row(12)] },
      meeting: { standings: [{ metre_laps: 1_012 }], rounds: [] },
    } as unknown as Parameters<typeof runMetreLapDigits>[0];
    expect(runMetreLapDigits(run)).toBe(4);
    expect(runMetreLapDigits({ track: { marks_per_lap: 50 }, standings: [] })).toBe(2);
    const result = (marks_per_lap?: number) =>
      ({ entries: [row(7)], standings_after: [row(1_012)], marks_per_lap }) as RaceResult;
    expect(runMetreLapDigits({ ...run, track: {} })).toBe(1);
    expect(resultMetreLapDigits(result())).toBe(1);
    expect(resultMetreLapDigits(result(150))).toBe(4);
    expect(resultMetreLapDigits(result(20_000))).toBe(5);
  });
});

describe('laps with the metre lap', () => {
  it('take the marks behind a comma, filled up with zeros', () => {
    expect(lapsWithMetreLap(123, 47, 3)).toBe('123,047');
    expect(lapsWithMetreLap(123, 0, 3)).toBe('123,000');
    expect(lapsWithMetreLap(1_234, 1_047, 4)).toBe('1234,1047');
    expect(lapsWithMetreLap(0, 5, 2)).toBe('0,05');
  });

  it('take the marks as entered without the marks per lap', () => {
    const digits = metreLapDigits(undefined, [47, 5]);
    expect(lapsWithMetreLap(123, 47, digits)).toBe('123,47');
    expect(lapsWithMetreLap(123, 5, digits)).toBe('123,5');
  });

  it('are the laps alone until it is entered', () => {
    expect(lapsWithMetreLap(123, undefined, 3)).toBe('123');
    expect(lapsWithMetreLap(123, null, 1)).toBe('123');
  });

  it('are two numbers in words, no decimal', () => {
    expect(spokenMetreLap(123, 47, de)).toBe('123 Runden und 47 Teilstriche');
    expect(spokenMetreLap(1, 1, en)).toBe('1 lap and 1 mark');
  });
});
