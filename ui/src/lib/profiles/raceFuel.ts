// The fuel, tires, driving style and rain of a race profile: their files,
// their fields of the race form and what is wrong with them.

import { limits } from '../limits';
import {
  minutes,
  positiveSeconds,
  roundSeconds,
  seconds,
  type NumberField,
  type Problem,
} from './shared';
import type { RaceFile, RaceForm } from './race';

/** How many times faster rain tires may wear on a dry track, as the
 * race profile's schema states. */
export const RAIN_DRY_FACTOR = { min: 1, max: 10 } as const;

/** Fuel for races and practice; amounts in percent of a full tank. */
type FuelFile = NonNullable<RaceFile['fuel']>;

export type RefuelFile = NonNullable<FuelFile['refuel']>;

export type EmptyTankFile = NonNullable<FuelFile['empty_tank']>;
/** Tire wear for races and practice; levels in percent of new tires. */
type TiresFile = NonNullable<RaceFile['tires']>;
export type WornFile = NonNullable<TiresFile['worn']>;
/** Fuel and tire wear by driving style. */
type DrivingStyleFile = NonNullable<RaceFile['driving_style']>;

export type StyleReference = NonNullable<DrivingStyleFile['reference']>;
/** The service's defaults of a driving style section's numbers. */
export const STYLE_DEFAULTS = { fast_factor: 1.5, slow_factor: 0.7, slow_percent: 20 } as const;
/** The most a factor of the driving style may be. */
export const MAX_STYLE_FACTOR = limits.style_factor;
/** Rain for races and practice. */
type RainFile = NonNullable<RaceFile['rain']>;
/** What the times of rain at random may be, in seconds, as the race
 * profile's schema states: the averages from `average`, the shortest times
 * from 0, all up to `max`. */
export const RAIN_TIMES = { average: 1, max: 86_400 } as const;
/** The service's defaults of the times of rain at random, for a file that
 * leaves them out; a new profile has others. */
export const RAIN_DEFAULTS = {
  average_dry_s: 1500,
  average_rain_s: 210,
  shortest_rain_s: 120,
  shortest_dry_s: 60,
} as const;

/** The levels of a reminder field (fuel or tires): whole percents from 1
 * to 99, each once, separated by commas, semicolons or spaces (`%` signs
 * are allowed), in the order typed; nothing typed means no
 * reminders. `null` when the text is not such a list. */
export function remindersFromText(text: string): number[] | null {
  const levels: number[] = [];
  for (const part of text.replaceAll('%', ' ').split(/[\s,;]+/)) {
    if (part === '') continue;
    if (!/^\d+$/.test(part)) return null;
    const level = Number(part);
    if (level < 1 || level > 99 || levels.includes(level)) return null;
    levels.push(level);
  }
  return levels;
}

/** Reminder levels as their field shows them: `50, 25, 10`. */
export function remindersText(levels: readonly number[]): string {
  return levels.join(', ');
}

/** A reminder field's text once it is left: the levels highest first, as
 * they are saved; text that is no list stays as typed, to be fixed. */
export function tidyReminders(text: string): string {
  const levels = remindersFromText(text);
  return levels === null ? text : remindersText(levels.sort((a, b) => b - a));
}

/** The reminders a file gets, highest first; none while the text is no
 * list (such a form is not saved). */
function remindersFile(text: string): number[] {
  return (remindersFromText(text) ?? []).sort((a, b) => b - a);
}

export function fuelForm(file: FuelFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return { fuel: false };
  const refuel = file.refuel;
  const empty = file.empty_tank;
  return {
    fuel: true,
    fuelConsumption: file.consumption_per_lap,
    fuelLow: file.low_level ?? form.fuelLow,
    fuelReminders: file.reminders ? remindersText(file.reminders) : form.fuelReminders,
    fuelRefuel: refuel?.mode ?? form.fuelRefuel,
    fuelRate: refuel?.mode === 'rate' ? refuel.per_second : form.fuelRate,
    fuelAmount: refuel?.mode === 'amount' ? refuel.amount : form.fuelAmount,
    fuelDelayS: file.delay_s ?? form.fuelDelayS,
    fuelEmpty: empty?.mode ?? form.fuelEmpty,
    fuelPenaltyS: empty?.mode === 'penalty' ? empty.penalty_s : form.fuelPenaltyS,
    fuelCarried: file.carry_between_heats ?? form.fuelCarried,
  };
}

export function fuelFile(form: RaceForm): FuelFile | null {
  if (!form.fuel) return null;
  const refuel: RefuelFile =
    form.fuelRefuel === 'rate'
      ? { mode: 'rate', per_second: form.fuelRate ?? 0 }
      : form.fuelRefuel === 'amount'
        ? { mode: 'amount', amount: form.fuelAmount ?? 0 }
        : { mode: 'full' };
  return {
    consumption_per_lap: form.fuelConsumption ?? 0,
    low_level: form.fuelLow ?? 0,
    reminders: remindersFile(form.fuelReminders),
    refuel,
    delay_s: roundSeconds(form.fuelDelayS ?? 0),
    empty_tank:
      form.fuelEmpty === 'penalty'
        ? { mode: 'penalty', penalty_s: roundSeconds(form.fuelPenaltyS ?? 0) }
        : { mode: 'laps_do_not_count' },
    carry_between_heats: form.fuelCarried,
  };
}

const percent = (value: NumberField, zero = false): boolean =>
  value !== null && Number.isFinite(value) && (zero ? value >= 0 : value > 0) && value <= 100;

export function fuelProblems(form: RaceForm): Problem[] {
  if (!form.fuel) return [];
  const problems: Problem[] = [];
  if (!percent(form.fuelConsumption)) problems.push({ key: 'profiles.problem.fuel_consumption' });
  if (!percent(form.fuelLow, true)) problems.push({ key: 'profiles.problem.fuel_low' });
  if (remindersFromText(form.fuelReminders) === null) {
    problems.push({ key: 'profiles.problem.fuel_reminders' });
  }
  const rate = form.fuelRate;
  const refuelOk =
    form.fuelRefuel === 'rate'
      ? rate !== null && Number.isFinite(rate) && rate > 0
      : form.fuelRefuel === 'amount'
        ? percent(form.fuelAmount)
        : true;
  if (!refuelOk) problems.push({ key: 'profiles.problem.fuel_refuel' });
  const delay = form.fuelDelayS;
  if (delay === null || !Number.isFinite(delay) || delay < 0) {
    problems.push({ key: 'profiles.problem.fuel_delay' });
  }
  if (form.fuelEmpty === 'penalty' && !positiveSeconds(form.fuelPenaltyS)) {
    problems.push({ key: 'profiles.problem.fuel_penalty' });
  }
  return problems;
}

export function tiresForm(file: TiresFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return { tires: false };
  const worn = file.worn;
  return {
    tires: true,
    tireWear: file.wear_per_lap ?? form.tireWear,
    tireWornLevel: file.worn_level ?? form.tireWornLevel,
    tireReminders: file.reminders ? remindersText(file.reminders) : form.tireReminders,
    // With rain, the rain section's (`rainForm`) take their place.
    tireChangeS: file.change_s ?? form.tireChangeS,
    tireWorn: worn?.mode ?? form.tireWorn,
    tirePenaltyS: worn?.mode === 'penalty' ? worn.penalty_s : form.tirePenaltyS,
    tireRisingAtLevelS: worn?.mode === 'rising_penalty' ? worn.at_level_s : form.tireRisingAtLevelS,
    tireRisingAtZeroS: worn?.mode === 'rising_penalty' ? worn.at_zero_s : form.tireRisingAtZeroS,
    tireWrongTypeS: file.wrong_type_penalty_s ?? form.tireWrongTypeS,
    tireRainDryFactor: file.rain_tires_dry_factor ?? form.tireRainDryFactor,
    tireCarried: file.carry_between_heats ?? form.tireCarried,
  };
}

/** The tires section: tire wear. With rain, the change time and the
 * penalty for the wrong type are the rain section's; without, they stay
 * here, the penalty (which has no effect then, and no field) left out
 * rather than refused when it is no time. */
export function tiresFile(form: RaceForm): TiresFile | null {
  if (!form.tires) return null;
  const worn: WornFile =
    form.tireWorn === 'penalty'
      ? { mode: 'penalty', penalty_s: roundSeconds(form.tirePenaltyS ?? 0) }
      : form.tireWorn === 'rising_penalty'
        ? {
            mode: 'rising_penalty',
            at_level_s: roundSeconds(form.tireRisingAtLevelS ?? 0),
            at_zero_s: roundSeconds(form.tireRisingAtZeroS ?? 0),
          }
        : { mode: 'laps_do_not_count' };
  return {
    wear_per_lap: form.tireWear ?? 0,
    worn_level: form.tireWornLevel ?? 0,
    reminders: remindersFile(form.tireReminders),
    ...(form.rain ? {} : { change_s: roundSeconds(form.tireChangeS ?? 0) }),
    worn,
    ...(form.rain || !zeroOrMoreSeconds(form.tireWrongTypeS)
      ? {}
      : { wrong_type_penalty_s: roundSeconds(form.tireWrongTypeS ?? 0) }),
    rain_tires_dry_factor: form.tireRainDryFactor ?? 1,
    carry_between_heats: form.tireCarried,
  };
}

export function drivingStyleForm(
  file: DrivingStyleFile | null | undefined,
  form: RaceForm,
): Partial<RaceForm> {
  if (!file) return { styleFuel: false, styleTires: false };
  return {
    styleFuel: file.fuel ?? true,
    styleTires: file.tires ?? true,
    styleReference: file.reference ?? form.styleReference,
    styleFastFactor: file.fast_factor ?? form.styleFastFactor,
    styleSlowFactor: file.slow_factor ?? form.styleSlowFactor,
    styleSlowPercent: file.slow_percent ?? form.styleSlowPercent,
  };
}

/** Whether fuel or tires follow the driving style, so the section is
 * written. */
const styleOn = (form: RaceForm): boolean => form.styleFuel || form.styleTires;

export function drivingStyleFile(form: RaceForm): DrivingStyleFile | null {
  if (!styleOn(form)) return null;
  return {
    fuel: form.styleFuel,
    tires: form.styleTires,
    reference: form.styleReference,
    fast_factor: form.styleFastFactor ?? 0,
    slow_factor: form.styleSlowFactor ?? 0,
    slow_percent: form.styleSlowPercent ?? 0,
  };
}

/** A row of the editor's table of fuel and tires, a column each. */
export type FuelTireRow =
  'consumption' | 'reminders' | 'level' | 'pit' | 'consequence' | 'carried' | 'style';

/** The rows of the fuel and tires table: only the first (saying both are
 * off) while neither is on; what drivers take to their next heat only in
 * races in heats. A column that is off leaves its cells below the first
 * empty. */
export function fuelTireRows(form: RaceForm): FuelTireRow[] {
  if (!form.fuel && !form.tires) return ['consumption'];
  return [
    'consumption',
    'reminders',
    'level',
    'pit',
    'consequence',
    ...(form.meeting !== 'none' ? (['carried'] as const) : []),
    'style',
  ];
}

/** Whether the editor shows the fields of the driving style: when fuel or
 * tires that are on follow it, or while they have a problem (which keeps
 * the form from being saved, so it must stay in reach). */
export function styleShown(form: RaceForm): boolean {
  return (
    (form.fuel && form.styleFuel) ||
    (form.tires && form.styleTires) ||
    drivingStyleProblems(form).length > 0
  );
}

export function drivingStyleProblems(form: RaceForm): Problem[] {
  if (!styleOn(form)) return [];
  const problems: Problem[] = [];
  const factor = (value: NumberField) =>
    value !== null && Number.isFinite(value) && value > 0 && value <= MAX_STYLE_FACTOR;
  if (!factor(form.styleFastFactor) || !factor(form.styleSlowFactor)) {
    problems.push({ key: 'profiles.problem.style_factor', params: { max: MAX_STYLE_FACTOR } });
  }
  if (!percent(form.styleSlowPercent)) {
    problems.push({ key: 'profiles.problem.style_slow_percent' });
  }
  return problems;
}

export function rainForm(file: RainFile | null | undefined, form: RaceForm): Partial<RaceForm> {
  if (!file) return { rain: false };
  // A missing `random` means the defaults, `null` none. The service gives
  // average times only, also of a file it read with the fields of before.
  const random = file.random === null ? null : { ...RAIN_DEFAULTS, ...file.random };
  return {
    rain: true,
    rainRandom: random !== null,
    ...(random && {
      rainAverageDryMin: minutes(random.average_dry_s),
      rainAverageMin: minutes(random.average_rain_s),
      rainShortestMin: minutes(random.shortest_rain_s),
      rainShortestDryMin: minutes(random.shortest_dry_s),
    }),
    rainWarningS: file.warning_s ?? form.rainWarningS,
    // Missing in older files, which kept them in the tires section.
    ...(file.tire_change_s != null ? { tireChangeS: file.tire_change_s } : {}),
    ...(file.wrong_type_penalty_s != null ? { tireWrongTypeS: file.wrong_type_penalty_s } : {}),
  };
}

export function rainFile(form: RaceForm): RainFile | null {
  if (!form.rain) return null;
  return {
    random: form.rainRandom
      ? {
          average_dry_s: seconds(form.rainAverageDryMin ?? 0),
          average_rain_s: seconds(form.rainAverageMin ?? 0),
          shortest_rain_s: seconds(form.rainShortestMin ?? 0),
          shortest_dry_s: seconds(form.rainShortestDryMin ?? 0),
        }
      : null,
    warning_s: roundSeconds(form.rainWarningS ?? 0),
    // Every lane has a tire type with rain, also without tire wear.
    tire_change_s: roundSeconds(form.tireChangeS ?? 0),
    wrong_type_penalty_s: roundSeconds(form.tireWrongTypeS ?? 0),
  };
}

export const zeroOrMoreSeconds = (value: NumberField): boolean =>
  value !== null && Number.isFinite(value) && value >= 0;

export function tireProblems(form: RaceForm): Problem[] {
  if (!form.tires) return [];
  const problems: Problem[] = [];
  if (!percent(form.tireWear)) problems.push({ key: 'profiles.problem.tire_wear' });
  if (!percent(form.tireWornLevel, true))
    problems.push({ key: 'profiles.problem.tire_worn_level' });
  if (remindersFromText(form.tireReminders) === null) {
    problems.push({ key: 'profiles.problem.tire_reminders' });
  }
  // With rain the change time is the rain tab's (`rainProblems`).
  if (!form.rain && !positiveSeconds(form.tireChangeS)) {
    problems.push({ key: 'profiles.problem.tire_change' });
  }
  const wornOk =
    form.tireWorn === 'penalty'
      ? positiveSeconds(form.tirePenaltyS)
      : form.tireWorn === 'rising_penalty'
        ? zeroOrMoreSeconds(form.tireRisingAtLevelS) && zeroOrMoreSeconds(form.tireRisingAtZeroS)
        : true;
  if (!wornOk) problems.push({ key: 'profiles.problem.tire_penalty' });
  problems.push(...rainDryFactorProblems(form));
  return problems;
}

/** The problem of the wear of rain tires on a dry track, written with tire
 * wear whether rain is on or not. */
function rainDryFactorProblems(form: RaceForm): Problem[] {
  if (!form.tires) return [];
  const factor = form.tireRainDryFactor;
  if (
    factor === null ||
    !Number.isFinite(factor) ||
    factor < RAIN_DRY_FACTOR.min ||
    factor > RAIN_DRY_FACTOR.max
  ) {
    return [{ key: 'profiles.problem.tire_factor', params: { ...RAIN_DRY_FACTOR } }];
  }
  return [];
}

/** Whether the tires column of the fuel tab shows the wear of rain tires
 * on a dry track: while tire wear and rain are on, or while it has a
 * problem (which keeps the form from being saved, so it must stay in
 * reach). */
export function rainDryFactorShown(form: RaceForm): boolean {
  return form.tires && (form.rain || rainDryFactorProblems(form).length > 0);
}

/** What is wrong with the times of rain at random, each kind of mistake
 * once: a time out of range, an average below the shortest time, an average
 * below the warning, which comes in full before every change. */
function randomRainProblems(form: RaceForm): Problem[] {
  const time = (value: NumberField) =>
    value !== null && Number.isFinite(value) ? seconds(value) : NaN;
  const phases = [
    [time(form.rainAverageDryMin), time(form.rainShortestDryMin)],
    [time(form.rainAverageMin), time(form.rainShortestMin)],
  ];
  const within = (value: number, least: number) => value >= least && value <= RAIN_TIMES.max;
  if (
    !phases.every(
      ([average, shortest]) => within(average, RAIN_TIMES.average) && within(shortest, 0),
    )
  ) {
    return [
      {
        key: 'profiles.problem.rain_times',
        params: { min: RAIN_TIMES.average, max: RAIN_TIMES.max / 3600 },
      },
    ];
  }
  const problems: Problem[] = [];
  if (phases.some(([average, shortest]) => average < shortest)) {
    problems.push({ key: 'profiles.problem.rain_below_shortest' });
  }
  if (phases.some(([average]) => average < (form.rainWarningS ?? 0))) {
    problems.push({ key: 'profiles.problem.rain_below_warning' });
  }
  return problems;
}

export function rainProblems(form: RaceForm): Problem[] {
  if (!form.rain) return [];
  const problems: Problem[] = [];
  if (form.rainRandom) problems.push(...randomRainProblems(form));
  if (!zeroOrMoreSeconds(form.rainWarningS))
    problems.push({ key: 'profiles.problem.rain_warning' });
  // The tires in the rain, with and without tire wear.
  if (!positiveSeconds(form.tireChangeS)) problems.push({ key: 'profiles.problem.tire_change' });
  if (!zeroOrMoreSeconds(form.tireWrongTypeS)) {
    problems.push({ key: 'profiles.problem.tire_wrong_type' });
  }
  return problems;
}
