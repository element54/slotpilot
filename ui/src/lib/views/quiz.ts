// The quiz questions of the slide show in words. The service asks for a
// fun fact and gives the answers, the right one among them (`quiz.rs` in
// slotpilot-store); this makes the question and the answers, and explains
// the right one with the words of the fact. A kind asked for needs a case
// here and its question (`quiz.…` in i18n).

import type { FunFact, Quiz } from '../api';
import { WEEKDAYS, weekdayName } from '../backup';
import { shownName } from '../driverNames';
import type { Translate } from '../i18n';
import { laneNumber } from '../lanes';
import { factText } from './funFacts';

/** A question as a slide shows it. */
export interface QuizText {
  question: string;
  /** The track it is about, if there are several. */
  track: string | null;
  answers: string[];
  /** Why the right answer is right. */
  explanation: string;
}

/** The letter of the answer at `index`. */
export const answerLetter = (index: number) => String.fromCharCode(65 + index);

/** `fact` with `value` in the place of its own number. */
function withNumber(fact: FunFact, value: number): FunFact {
  switch (fact.kind) {
    case 'distance':
      return { ...fact, metres: value };
    case 'busiest_day':
      return { ...fact, laps: value };
    case 'driving_time':
    case 'undisturbed_race':
      return { ...fact, seconds: value };
    case 'photo_finish':
      return { ...fact, gap_s: value };
    case 'scaled_speed':
      return { ...fact, metres_per_s: value };
    case 'lead_changes':
      return { ...fact, changes: value };
    case 'chaos_record':
      return { ...fact, pauses: value };
    default:
      return fact;
  }
}

function question(fact: FunFact, t: Translate): string {
  switch (fact.kind) {
    case 'distance':
      if (fact.driver) return t('quiz.distance.driver', { name: shownName(fact.driver) });
      return fact.year === null
        ? t('quiz.distance.all')
        : t('quiz.distance.year', { year: String(fact.year) });
    case 'most_loyal':
      return t(`quiz.most_loyal.${fact.last_year ? 'last_year' : 'ever'}`);
    case 'favourite_lane':
      return t('quiz.favourite_lane', { name: shownName(fact.driver) });
    case 'busiest_day':
    case 'driving_time':
    case 'undisturbed_race':
    case 'photo_finish':
    case 'scaled_speed':
    case 'lead_changes':
    case 'chaos_record':
    case 'winning_streak':
    case 'most_laps_in_a_day':
    case 'start_to_finish':
    case 'rain_king':
    case 'fastest_reaction':
    case 'lucky_lane':
    case 'most_driven_lane':
    case 'busiest_time':
      return t(`quiz.${fact.kind}`);
    default:
      // The service asks for no other.
      return factText(fact, t, 'en').title;
  }
}

/** `quiz` in words, in the `language` of `t`. */
export function quizText(quiz: Quiz, t: Translate, language: string): QuizText {
  const { fact } = quiz;
  const told = factText(fact, t, language);
  const answers = quiz.answers.map((answer) => {
    switch (answer.kind) {
      case 'driver':
        return shownName(answer.driver);
      case 'lane':
        return laneNumber(t, answer.lane);
      case 'weekday':
        return weekdayName(WEEKDAYS[answer.weekday - 1], language);
      case 'number':
        return factText(withNumber(fact, answer.value), t, language).value;
    }
  });
  // With a driver to find, the number is news as well.
  const named = quiz.answers[quiz.right]?.kind === 'driver';
  return {
    question: question(fact, t),
    track: 'track' in fact && fact.track ? t('fun_fact.at', { track: fact.track.name }) : null,
    answers,
    explanation: named ? `${told.value}. ${told.text}` : told.text,
  };
}
