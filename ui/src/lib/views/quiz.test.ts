import { describe, expect, it } from 'vitest';
import type { FunFact, Quiz } from '../api';
import { translate, type Language } from '../i18n';
import { answerLetter, quizText } from './quiz';

const driver = (id: number, name: string) => ({
  id,
  name,
  short_name: name.slice(0, 3).toUpperCase(),
});
const [anna, ben, cleo] = ['Anna', 'Ben', 'Cleo'].map((name, index) => driver(index + 1, name));
const day = '2026-03-01';

const told = (quiz: Quiz, language: Language) =>
  quizText(quiz, (key, params) => translate(language, key, params), language);
const drivers = [ben, anna, cleo].map((who) => ({ kind: 'driver' as const, driver: who }));
const numbers = (...values: number[]) =>
  values.map((value) => ({ kind: 'number' as const, value }));
const plain = (words: string) => words.replace(/[\u00a0\u202f]/g, ' ');

describe('quizText', () => {
  it('asks for a driver and tells the number with the answer', () => {
    const fact: FunFact = { kind: 'most_laps_in_a_day', driver: anna, day, laps: 412 };
    const text = told({ fact, answers: drivers, right: 1 }, 'de');
    expect({ ...text, explanation: plain(text.explanation) }).toEqual({
      question: 'Wer ist die meisten Runden an einem Tag gefahren?',
      track: null,
      answers: ['Ben', 'Anna', 'Cleo'],
      explanation:
        '412 Runden. So viele ist Anna am 1. März 2026 gefahren. An einem Tag hat das sonst niemand geschafft.',
    });
  });

  it('gives numbers in the words of the fact', () => {
    const speed: FunFact = {
      kind: 'scaled_speed',
      metres_per_s: 2,
      scale: 32,
      approximate: false,
    };
    const quiz = { fact: speed, answers: numbers(1.481, 2, 2.7, 3.645), right: 1 };
    expect(told(quiz, 'en').answers).toEqual(['171 km/h', '230 km/h', '311 km/h', '420 km/h']);
    const time: FunFact = { kind: 'driving_time', seconds: 36_000 };
    const hours = { fact: time, answers: numbers(8_789, 14_063, 22_500, 36_000), right: 3 };
    expect(told(hours, 'de').answers).toEqual([
      '2 Stunden',
      '3 Stunden',
      '6 Stunden',
      '10 Stunden',
    ]);
    const race: FunFact = { kind: 'undisturbed_race', day, heat: false, seconds: 600 };
    const minutes = { fact: race, answers: numbers(146, 234, 375, 600), right: 3 };
    expect(told(minutes, 'en').answers).toEqual([
      '2 minutes',
      '3 minutes',
      '6 minutes',
      '10 minutes',
    ]);
    const finish: FunFact = {
      kind: 'photo_finish',
      day,
      gap_s: 0.001,
      laps: 40,
      first: null,
      second: null,
    };
    const gaps = { fact: finish, answers: numbers(0.001, 0.003, 0.005, 0.008), right: 0 };
    expect(new Set(told(gaps, 'de').answers).size).toBe(4);
  });

  it('names lanes, weekdays and the track', () => {
    const lane: FunFact = {
      kind: 'most_driven_lane',
      track: { id: 'home', name: 'Home' },
      lane: 2,
      laps: 900,
      percent: 40,
    };
    const lanes = [3, 2, 1].map((lane) => ({ kind: 'lane' as const, lane }));
    const text = told({ fact: lane, answers: lanes, right: 1 }, 'en');
    expect({ ...text, explanation: plain(text.explanation) }).toEqual({
      question: 'Which lane have the most laps been driven on?',
      track: 'Track: Home',
      answers: ['Lane 3', 'Lane 2', 'Lane 1'],
      explanation: '900 laps have been driven here, 40 % of all.',
    });
    const busy: FunFact = { kind: 'busiest_time', weekday: 5, percent: 55, hour: null };
    const days = [7, 5, 1].map((weekday) => ({ kind: 'weekday' as const, weekday }));
    expect(told({ fact: busy, answers: days, right: 1 }, 'de').answers).toEqual([
      'Sonntag',
      'Freitag',
      'Montag',
    ]);
  });

  it('tells the answers apart by letters', () => {
    expect([0, 1, 2, 3].map(answerLetter)).toEqual(['A', 'B', 'C', 'D']);
  });
});
