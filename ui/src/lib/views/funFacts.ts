// The fun facts of the slide show in words: the service gives a kind and
// values (`fun_facts.rs` in slotpilot-store), and this makes a headline, a
// large value and a sentence or two of them. A new kind needs a case here
// and its texts (`fun_fact.…` in i18n).

import type { FactComparison, FunFact } from '../api';
import { WEEKDAYS, weekdayName } from '../backup';
import { shownName, shownTeam } from '../driverNames';
import { formatDate, formatMonth, formatNumber, formatSeconds, formatWhen } from '../format';
import { localNumber, type MessageKey, type Translate } from '../i18n';
import { laneNumber } from '../lanes';
import { speedOf } from '../timing';

/** A fact as a slide shows it. */
export interface FactText {
  title: string;
  /** The number or what else it is about, shown large. */
  value: string;
  text: string;
  /** What else there is to say, smaller. */
  more: string | null;
}

/** How many whole years there are from `from` to `to` (`YYYY-MM-DD`). */
export function wholeYears(from: string, to: string): number {
  const years = Number(to.slice(0, 4)) - Number(from.slice(0, 4));
  return to.slice(5) < from.slice(5) ? years - 1 : years;
}

/** `fact` in words, in the `language` of `t`. */
export function factText(fact: FunFact, t: Translate, language: string): FactText {
  const number = (value: number, digits = 0) =>
    formatNumber(value, language, digits, { upTo: true });
  // On one line, wherever the sentence breaks.
  const day = (when: string) => formatDate(when, language, 'long').replaceAll(' ', '\u00a0');
  const counted = (key: MessageKey, count: number) => t(key, { count: localNumber(count) });
  const laps = (count: number) => counted('fun_fact.n_laps', count);
  const races = (count: number) => counted('fun_fact.n_races', count);
  const wins = (count: number) => counted('fun_fact.n_wins', count);
  const km = (metres: number) => number(metres / 1_000, metres < 100_000 ? 1 : 0);
  const compared = ({ place, times }: FactComparison) => counted(`fun_fact.place.${place}`, times);
  const at = (track: { name: string } | null) => track && t('fun_fact.at', { track: track.name });
  const run = ({ heat }: { heat: boolean }) => (heat ? 'heat' : 'race');
  const starter = ({ driver, team }: StarterOf) =>
    team !== null ? shownTeam({ name: team }) : driver ? shownName(driver) : '';

  switch (fact.kind) {
    case 'distance': {
      const { driver, year, scaled } = fact;
      const comparison = compared(fact.comparison);
      return {
        title: t('fun_fact.distance.title'),
        value: t(fact.approximate ? 'fun_fact.about_km' : 'fun_fact.km', { km: km(fact.metres) }),
        text: driver
          ? t('fun_fact.distance.driver', { name: shownName(driver), comparison })
          : year !== null
            ? t('fun_fact.distance.year', { year: String(year), comparison })
            : t('fun_fact.distance.all', { comparison }),
        more:
          scaled &&
          t('fun_fact.distance.scaled', {
            scale: String(scaled.scale),
            km: km(scaled.metres),
            comparison: compared(scaled.comparison),
          }),
      };
    }
    case 'milestone': {
      const { driver, day: reached } = fact;
      const left = counted(`fun_fact.n_${fact.of}`, fact.remaining);
      const name = driver ? shownName(driver) : '';
      const whose = driver ? 'driver' : 'track';
      return {
        title: t(reached === null ? 'fun_fact.milestone.soon' : 'fun_fact.milestone.title'),
        value: counted(`fun_fact.n_${fact.of}`, fact.number),
        text:
          reached === null
            ? t(`fun_fact.milestone.${whose}_soon`, { name, left })
            : t(`fun_fact.milestone.${whose}`, { name, day: day(reached) }),
        more: null,
      };
    }
    case 'on_this_day': {
      const name = fact.winner && shownName(fact.winner);
      const winner =
        name &&
        (fact.races === 1
          ? t('fun_fact.on_this_day.winner', { name })
          : t('fun_fact.on_this_day.most_wins', { name, wins: wins(fact.wins) }));
      const first = fact.first && t('fun_fact.on_this_day.first');
      return {
        title: t('fun_fact.on_this_day.title'),
        value: counted('fun_fact.on_this_day.value', fact.years),
        text: t('fun_fact.on_this_day.text', {
          day: day(fact.day),
          races: races(fact.races),
          laps: laps(fact.laps),
        }),
        more: [first, winner].filter(Boolean).join(' ') || null,
      };
    }
    case 'first_race':
      return {
        title: t('fun_fact.first_race.title'),
        value: counted('fun_fact.on_this_day.value', fact.years),
        text: t('fun_fact.first_race.text', {
          name: shownName(fact.driver),
          day: day(fact.day),
          races: races(fact.races),
        }),
        more: null,
      };
    case 'busiest_day':
      return {
        title: t('fun_fact.busiest_day.title'),
        value: laps(fact.laps),
        text: t('fun_fact.busiest_day.text', { day: day(fact.day) }),
        more: null,
      };
    case 'most_starters':
      return {
        title: t('fun_fact.most_starters.title'),
        value: counted('fun_fact.most_starters.value', fact.starters),
        text: t('fun_fact.most_starters.text', { day: day(fact.day) }),
        more: null,
      };
    case 'winning_streak': {
      const how = fact.running ? 'running' : fact.first === fact.last ? 'one_day' : 'text';
      return {
        title: t('fun_fact.winning_streak.title'),
        value: counted('fun_fact.winning_streak.value', fact.wins),
        text: t(`fun_fact.winning_streak.${how}`, {
          name: shownName(fact.driver),
          first: day(fact.first),
          last: day(fact.last),
        }),
        more: null,
      };
    }
    case 'most_laps_in_a_day':
      return {
        title: t('fun_fact.most_laps_in_a_day.title'),
        value: laps(fact.laps),
        text: t('fun_fact.most_laps_in_a_day.text', {
          name: shownName(fact.driver),
          day: day(fact.day),
        }),
        more: null,
      };
    case 'photo_finish': {
      const { first, second } = fact;
      const how = { day: day(fact.day), laps: laps(fact.laps) };
      return {
        title: t('fun_fact.photo_finish.title'),
        value: `${formatSeconds(fact.gap_s)} s`,
        text:
          first && second
            ? t('fun_fact.photo_finish.text', {
                ...how,
                first: starter(first),
                second: starter(second),
              })
            : t('fun_fact.photo_finish.unnamed', how),
        more: t('fun_fact.photo_finish.more'),
      };
    }
    case 'rivals':
      return {
        title: t('fun_fact.rivals.title'),
        value: `${number(fact.first_ahead)} : ${number(fact.second_ahead)}`,
        text: t('fun_fact.rivals.text', {
          first: shownName(fact.first),
          second: shownName(fact.second),
          races: races(fact.races),
          since: day(fact.since),
        }),
        more: t('fun_fact.rivals.more'),
      };
    case 'nemesis':
      return {
        title: t('fun_fact.nemesis.title'),
        value: t('fun_fact.nemesis.value', {
          ahead: number(fact.winner_ahead),
          races: races(fact.races),
        }),
        text: t('fun_fact.nemesis.text', {
          winner: shownName(fact.winner),
          other: shownName(fact.other),
        }),
        more: t('fun_fact.nemesis.more', {
          other: shownName(fact.other),
          wins: wins(fact.other_wins),
        }),
      };
    case 'favourite_lane':
      return {
        title: t('fun_fact.favourite_lane.title'),
        value: laneNumber(t, fact.lane),
        text: t('fun_fact.favourite_lane.text', {
          name: shownName(fact.driver),
          percent: number(fact.percent),
        }),
        more: at(fact.track),
      };
    case 'most_improved':
      return {
        title: t('fun_fact.most_improved.title', { month: formatMonth(fact.month, language) }),
        value: `−${formatSeconds(fact.before_s - fact.now_s)} s`,
        text: t('fun_fact.most_improved.text', {
          name: shownName(fact.driver),
          before: formatSeconds(fact.before_s),
          now: formatSeconds(fact.now_s),
        }),
        more: at(fact.track),
      };
    case 'comeback':
      return {
        title: t('fun_fact.comeback.title'),
        // 365 days with a leap day in them are a year as well.
        value: counted('fun_fact.comeback.value', Math.max(1, wholeYears(fact.left, fact.back))),
        text: t('fun_fact.comeback.text', {
          name: shownName(fact.driver),
          back: day(fact.back),
          left: day(fact.left),
        }),
        // The day of the return is told already.
        more: fact.race_days > 1 ? counted('fun_fact.comeback.more', fact.race_days - 1) : null,
      };
    case 'most_loyal':
      return {
        title: t('fun_fact.most_loyal.title'),
        value: t('fun_fact.most_loyal.value', {
          days: number(fact.race_days),
          of: number(fact.of),
        }),
        text: t(`fun_fact.most_loyal.${fact.last_year ? 'last_year' : 'ever'}`, {
          name: shownName(fact.driver),
        }),
        more: null,
      };
    case 'lap_twins': {
      const names = new Intl.ListFormat(language).format(fact.drivers.map(shownName));
      return {
        title: t(`fun_fact.lap_twins.${fact.drivers.length > 2 ? 'triplets' : 'title'}`),
        value: `${formatSeconds(fact.time_s)} s`,
        text: t('fun_fact.lap_twins.text', { names }),
        more: at(fact.track),
      };
    }
    case 'lucky_lane':
      return {
        title: t('fun_fact.lucky_lane.title'),
        value: laneNumber(t, fact.lane),
        text: t('fun_fact.lucky_lane.text', { wins: wins(fact.wins), races: races(fact.races) }),
        more: at(fact.track),
      };
    case 'driving_time': {
      const hours = Math.floor(fact.seconds / 3_600);
      const days = Math.floor(hours / 24);
      const rest = counted('fun_fact.n_hours', hours % 24);
      return {
        title: t('fun_fact.driving_time.title'),
        value:
          days === 0
            ? rest
            : hours % 24 === 0
              ? counted('fun_fact.n_days', days)
              : t('fun_fact.and', { first: counted('fun_fact.n_days', days), second: rest }),
        text: t('fun_fact.driving_time.text'),
        more: null,
      };
    }
    case 'busiest_time': {
      const { hour } = fact;
      const clock = (at: number) =>
        new Date(Date.UTC(2024, 0, 1, at)).toLocaleTimeString(language, {
          hour: 'numeric',
          timeZone: 'UTC',
        });
      return {
        title: t('fun_fact.busiest_time.title'),
        value: weekdayName(WEEKDAYS[fact.weekday - 1], language),
        text: t('fun_fact.busiest_time.text', { percent: number(fact.percent) }),
        more:
          hour === null
            ? null
            : t('fun_fact.busiest_time.hour', { from: clock(hour), to: clock(hour + 1) }),
      };
    }
    case 'scaled_speed':
      return {
        title: t('fun_fact.scaled_speed.title'),
        value: t('fun_fact.scaled_speed.value', {
          kmh: number(speedOf(fact.metres_per_s, fact.scale).kmh),
        }),
        text: t('fun_fact.scaled_speed.text', { scale: String(fact.scale) }),
        more: null,
      };
    case 'sixty_seconds':
      return {
        title: t('fun_fact.sixty_seconds.title'),
        value: laps(fact.laps),
        text:
          fact.metres === null
            ? t('fun_fact.sixty_seconds.text')
            : t(`fun_fact.sixty_seconds.${fact.approximate ? 'about_way' : 'way'}`, {
                metres: number(fact.metres),
              }),
        more: null,
      };
    case 'round_lap':
      return {
        title: t('fun_fact.round_lap.title'),
        value: t('fun_fact.round_lap.value', { number: number(fact.number) }),
        text:
          fact.lane === null
            ? t('fun_fact.round_lap.text', { day: day(fact.day) })
            : t('fun_fact.round_lap.lane', { day: day(fact.day), lane: fact.lane }),
        more: at(fact.track),
      };
    case 'busiest_minute':
      return {
        title: t('fun_fact.busiest_minute.title'),
        value: laps(fact.laps),
        text: t('fun_fact.busiest_minute.text', {
          when: formatWhen(fact.at, language),
          lanes: counted('fun_fact.n_lanes', fact.lanes),
        }),
        more: null,
      };
    case 'most_driven_lane':
      return {
        title: t('fun_fact.most_driven_lane.title'),
        value: laneNumber(t, fact.lane),
        text: t('fun_fact.most_driven_lane.text', {
          laps: laps(fact.laps),
          percent: number(fact.percent),
        }),
        more: at(fact.track),
      };
    case 'longest_drive':
      return {
        title: t('fun_fact.longest_drive.title'),
        value: counted('fun_fact.longest_drive.value', fact.minutes),
        text: t('fun_fact.longest_drive.text', {
          lane: fact.lane,
          day: day(fact.day),
          laps: laps(fact.laps),
        }),
        more: at(fact.track),
      };
    case 'catch_up':
      return {
        title: t('fun_fact.catch_up.title'),
        value: t('fun_fact.catch_up.value', { from: fact.from, to: fact.to }),
        text: t(`fun_fact.catch_up.${run(fact)}`, {
          name: starter(fact.who),
          day: day(fact.day),
          from: fact.from,
          to: fact.to,
        }),
        more: null,
      };
    case 'lead_changes':
      return {
        title: t('fun_fact.lead_changes.title'),
        value: counted('fun_fact.lead_changes.value', fact.changes),
        text: t(`fun_fact.lead_changes.${run(fact)}`, {
          day: day(fact.day),
          starters: fact.starters,
        }),
        more: null,
      };
    case 'start_to_finish':
      return {
        title: t('fun_fact.start_to_finish.title'),
        value: wins(fact.wins),
        text: t('fun_fact.start_to_finish.text', { name: shownName(fact.driver) }),
        more: null,
      };
    case 'fastest_reaction':
      return {
        title: t('fun_fact.fastest_reaction.title'),
        value: `${formatSeconds(fact.time_s)} s`,
        text: t('fun_fact.fastest_reaction.text', {
          name: shownName(fact.driver),
          day: day(fact.day),
        }),
        more: at(fact.track),
      };
    case 'chaos_record':
      return {
        title: t('fun_fact.chaos_record.title'),
        value: counted('fun_fact.chaos_record.value', fact.pauses),
        text: t(`fun_fact.chaos_record.${run(fact)}`, { day: day(fact.day) }),
        more: null,
      };
    case 'undisturbed_race':
      return {
        title: t('fun_fact.undisturbed_race.title'),
        value: counted('fun_fact.undisturbed_race.value', Math.floor(fact.seconds / 60)),
        text: t(`fun_fact.undisturbed_race.${run(fact)}`, { day: day(fact.day) }),
        more: null,
      };
    case 'fastest_pit_stop':
      return {
        title: t('fun_fact.fastest_pit_stop.title'),
        value: `${formatSeconds(fact.stood_s)} s`,
        text: t(
          `fun_fact.fastest_pit_stop.${!fact.tires ? 'fuel' : fact.fuel > 0 ? 'both' : 'tires'}`,
          { name: starter(fact.who), day: day(fact.day), fuel: number(fact.fuel) },
        ),
        more: null,
      };
    case 'last_drop':
      return {
        title: t('fun_fact.last_drop.title'),
        value: t('fun_fact.last_drop.value', {
          percent: number(fact.percent, 1),
        }).replace(' %', '\u00a0%'),
        text: t(`fun_fact.last_drop.${run(fact)}`, {
          name: starter(fact.who),
          day: day(fact.day),
        }),
        more: null,
      };
    case 'rain_king':
      return {
        title: t('fun_fact.rain_king.title'),
        value: wins(fact.wins),
        text: t('fun_fact.rain_king.text', {
          name: shownName(fact.driver),
          races: races(fact.races),
        }),
        more: null,
      };
  }
}

/** How many characters the longer line of `value` has at least when it
 * takes two lines, broken between words: the slide fits its size to it. */
export function twoLineLength(value: string): number {
  const words = value.split(' ');
  const lines = words.map((_, index) =>
    Math.max(words.slice(0, index).join(' ').length, words.slice(index).join(' ').length),
  );
  return Math.min(...lines);
}

type StarterOf = NonNullable<Extract<FunFact, { kind: 'photo_finish' }>['first']>;
