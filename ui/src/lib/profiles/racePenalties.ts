// The penalties, pit stops and driver changes of a race profile: their
// files, their fields of the race form and what is wrong with them.

import {
  minutes,
  positiveSeconds,
  roundSeconds,
  seconds,
  wholeAtLeastOne,
  type NumberField,
  type Problem,
  type Schemas,
} from './shared';
import type { RaceFile, RaceForm } from './race';

/** How the drivers of a team take turns. */
type DriverChangesFile = NonNullable<RaceFile['driver_changes']>;

/** What breaking a rule of driver changes brings. */
type BreachFile = Schemas['RaceProfileChangeBreach'];

/** A rule of driver changes in the form: on, its limit, and what breaking
 * it brings (`warn` or a penalty with its amount). */
export interface ChangeRuleForm {
  on: boolean;
  limit: NumberField;
  then: 'warn' | PenaltyFile['kind'];
  amount: NumberField;
}

/** Pit stops: which count, and the limits of a race. */
type PitStopsFile = NonNullable<RaceFile['pit_stops']>;

/** A penalty in a race profile; times in seconds. */
export type PenaltyFile = Schemas['RaceProfilePenalty'];

type PenaltiesFile = NonNullable<RaceFile['penalties']>;

/** A penalty in the form: its kind and amount (seconds or laps). */
export interface PenaltyForm {
  kind: PenaltyFile['kind'];
  amount: NumberField;
}

/** The kinds of penalty, in the order the form offers them. */
export const PENALTY_KINDS = ['time', 'laps', 'stop_and_go', 'disqualified'] as const;

/** How a stop-and-go is served unless the profile says otherwise. */
export const STOP_AND_GO = { stand_s: 5, within_laps: 3, replacement_s: 20 };

function penaltyForm(file: PenaltyFile): PenaltyForm {
  switch (file.kind) {
    case 'time':
      return { kind: 'time', amount: file.time_s };
    case 'laps':
      return { kind: 'laps', amount: file.laps };
    default:
      return { kind: file.kind, amount: null };
  }
}

/** The penalty of a form without problems. */
function penaltyFile(form: PenaltyForm): PenaltyFile {
  switch (form.kind) {
    case 'time':
      return { kind: 'time', time_s: roundSeconds(form.amount ?? 0) };
    case 'laps':
      return { kind: 'laps', laps: form.amount ?? 0 };
    default:
      return { kind: form.kind };
  }
}

function penaltyAmountOk(form: PenaltyForm): boolean {
  switch (form.kind) {
    case 'time':
      return positiveSeconds(form.amount);
    case 'laps':
      return wholeAtLeastOne(form.amount);
    default:
      return true;
  }
}

export function penaltiesForm(
  file: PenaltiesFile | null | undefined,
  form: RaceForm,
): Partial<RaceForm> {
  if (!file) return {};
  const auto = (penalty: PenaltyFile | null | undefined, amount: NumberField) =>
    penalty ? penaltyForm(penalty) : { kind: 'none' as const, amount };
  const falseStart = auto(file.false_start, form.penaltyFalseStartAmount);
  const chaos = auto(file.chaos, form.penaltyChaosAmount);
  return {
    penaltyStandS: file.stop_and_go?.stand_s ?? STOP_AND_GO.stand_s,
    penaltyWithinLaps: file.stop_and_go?.within_laps ?? STOP_AND_GO.within_laps,
    penaltyReplacementS: file.stop_and_go?.replacement_s ?? STOP_AND_GO.replacement_s,
    penaltyCatalog: (file.catalog ?? []).map((named) => ({
      name: named.name,
      ...penaltyForm(named.penalty),
    })),
    penaltyFalseStart: falseStart.kind,
    penaltyFalseStartAmount: falseStart.amount ?? form.penaltyFalseStartAmount,
    penaltyChaos: chaos.kind,
    penaltyChaosAmount: chaos.amount ?? form.penaltyChaosAmount,
  };
}

/** The penalties section, or `null` while everything is as by default. */
export function penaltiesFile(form: RaceForm): PenaltiesFile | null {
  const stop_and_go = {
    stand_s: roundSeconds(form.penaltyStandS ?? STOP_AND_GO.stand_s),
    within_laps: form.penaltyWithinLaps ?? STOP_AND_GO.within_laps,
    replacement_s: roundSeconds(form.penaltyReplacementS ?? STOP_AND_GO.replacement_s),
  };
  const auto = (kind: RaceForm['penaltyFalseStart'], amount: NumberField) =>
    kind === 'none' ? null : penaltyFile({ kind, amount });
  const file = {
    stop_and_go,
    catalog: form.penaltyCatalog.map((named) => ({
      name: named.name.trim(),
      penalty: penaltyFile(named),
    })),
    false_start: auto(form.penaltyFalseStart, form.penaltyFalseStartAmount),
    chaos: auto(form.penaltyChaos, form.penaltyChaosAmount),
  };
  const isDefault =
    JSON.stringify(stop_and_go) === JSON.stringify(STOP_AND_GO) &&
    file.catalog.length === 0 &&
    file.false_start === null &&
    file.chaos === null;
  return isDefault ? null : file;
}

export function penaltyProblems(form: RaceForm): Problem[] {
  const problems: Problem[] = [];
  if (!positiveSeconds(form.penaltyStandS))
    problems.push({ key: 'profiles.problem.penalty_stand' });
  const within = form.penaltyWithinLaps;
  if (within === null || !Number.isInteger(within) || within < 0) {
    problems.push({ key: 'profiles.problem.penalty_within' });
  }
  if (!positiveSeconds(form.penaltyReplacementS)) {
    problems.push({ key: 'profiles.problem.penalty_replacement' });
  }
  for (const named of form.penaltyCatalog) {
    if (!named.name.trim()) problems.push({ key: 'profiles.problem.penalty_name' });
    if (!penaltyAmountOk(named)) problems.push({ key: 'profiles.problem.penalty_amount' });
  }
  for (const [kind, amount] of [
    [form.penaltyFalseStart, form.penaltyFalseStartAmount],
    [form.penaltyChaos, form.penaltyChaosAmount],
  ] as const) {
    if (kind !== 'none' && !penaltyAmountOk({ kind, amount })) {
      problems.push({ key: 'profiles.problem.penalty_amount' });
    }
  }
  return problems;
}

export function pitStopsForm(
  file: PitStopsFile | null | undefined,
  form: RaceForm,
): Partial<RaceForm> {
  if (!file) return {};
  const max = file.max ?? null;
  const min = file.min ?? null;
  const maxPenalty = max?.then.kind === 'penalty' ? penaltyForm(max.then.penalty) : null;
  const minPenalty = min ? penaltyForm(min.penalty) : null;
  return {
    pitMinStandS: file.min_stand_s ?? 1,
    pitMaxOn: max !== null,
    pitMax: max?.stops ?? form.pitMax,
    pitMaxThen: maxPenalty?.kind ?? 'no_refuel',
    pitMaxAmount: maxPenalty?.amount ?? form.pitMaxAmount,
    pitMinOn: min !== null,
    pitMin: min?.stops ?? form.pitMin,
    pitMinPenalty: minPenalty?.kind ?? form.pitMinPenalty,
    pitMinAmount: minPenalty?.amount ?? form.pitMinAmount,
  };
}

/** The pit stops section, or `null` while everything is as by default. */
export function pitStopsFile(form: RaceForm): PitStopsFile | null {
  const minStand = roundSeconds(form.pitMinStandS ?? 1);
  if (minStand === 1 && !form.pitMaxOn && !form.pitMinOn) return null;
  return {
    min_stand_s: minStand,
    ...(form.pitMaxOn
      ? {
          max: {
            stops: form.pitMax ?? 1,
            then:
              form.pitMaxThen === 'no_refuel'
                ? { kind: 'no_refuel' as const }
                : {
                    kind: 'penalty' as const,
                    penalty: penaltyFile({ kind: form.pitMaxThen, amount: form.pitMaxAmount }),
                  },
          },
        }
      : {}),
    ...(form.pitMinOn
      ? {
          min: {
            stops: form.pitMin ?? 1,
            penalty: penaltyFile({ kind: form.pitMinPenalty, amount: form.pitMinAmount }),
          },
        }
      : {}),
  };
}

export function driverChangesForm(
  file: DriverChangesFile | null | undefined,
  form: RaceForm,
): Partial<RaceForm> {
  const plan = file?.plan ?? null;
  const procedure = file?.procedure ?? null;
  const rule = (
    limit: number | undefined,
    then: BreachFile | undefined,
    fallback: ChangeRuleForm,
  ): ChangeRuleForm => {
    if (limit === undefined || then === undefined) return { ...fallback, on: false };
    const penalty = then.kind === 'penalty' ? penaltyForm(then.penalty) : null;
    return {
      on: true,
      limit,
      then: penalty?.kind ?? 'warn',
      amount: penalty?.amount ?? fallback.amount,
    };
  };
  return {
    changePlanOn: plan !== null,
    changeEveryMin: plan ? minutes(plan.every_s) : form.changeEveryMin,
    changeWarnS: plan?.warn_s ?? form.changeWarnS,
    changeProcedure: procedure?.kind ?? 'on_track',
    changeOffS: procedure?.kind === 'power_off' ? procedure.off_s : form.changeOffS,
    changeMinChanges: rule(
      file?.min_changes?.changes,
      file?.min_changes?.then,
      form.changeMinChanges,
    ),
    changeMaxStint: rule(
      file?.max_stint ? minutes(file.max_stint.stint_s) : undefined,
      file?.max_stint?.then,
      form.changeMaxStint,
    ),
    changeMinShare: rule(file?.min_share?.percent, file?.min_share?.then, form.changeMinShare),
  };
}

function breachFile(rule: ChangeRuleForm): BreachFile {
  return rule.then === 'warn'
    ? { kind: 'warn' }
    : { kind: 'penalty', penalty: penaltyFile({ kind: rule.then, amount: rule.amount }) };
}

/** The driver changes section, or `null` while nothing is planned. */
export function driverChangesFile(form: RaceForm): DriverChangesFile | null {
  const file: DriverChangesFile = {
    ...(form.changePlanOn
      ? {
          plan: {
            every_s: seconds(form.changeEveryMin ?? 0),
            warn_s: roundSeconds(form.changeWarnS ?? 0),
          },
        }
      : {}),
    ...(form.changeProcedure === 'pit' ? { procedure: { kind: 'pit' as const } } : {}),
    ...(form.changeProcedure === 'power_off'
      ? { procedure: { kind: 'power_off' as const, off_s: roundSeconds(form.changeOffS ?? 0) } }
      : {}),
    ...(form.changeMinChanges.on
      ? {
          min_changes: {
            changes: form.changeMinChanges.limit ?? 0,
            then: breachFile(form.changeMinChanges),
          },
        }
      : {}),
    ...(form.changeMaxStint.on
      ? {
          max_stint: {
            stint_s: seconds(form.changeMaxStint.limit ?? 0),
            then: breachFile(form.changeMaxStint),
          },
        }
      : {}),
    ...(form.changeMinShare.on
      ? {
          min_share: {
            percent: form.changeMinShare.limit ?? 0,
            then: breachFile(form.changeMinShare),
          },
        }
      : {}),
  };
  return Object.keys(file).length > 0 ? file : null;
}

export function driverChangeProblems(form: RaceForm): Problem[] {
  const problems: Problem[] = [];
  const every = form.changeEveryMin;
  const warn = form.changeWarnS;
  if (
    form.changePlanOn &&
    (every === null ||
      !positiveSeconds(every * 60) ||
      warn === null ||
      warn < 0 ||
      warn >= every * 60)
  ) {
    problems.push({ key: 'profiles.problem.change_plan' });
  }
  const { changeMinChanges: changes, changeMaxStint: stint, changeMinShare: share } = form;
  const penaltyOk = (rule: ChangeRuleForm) =>
    rule.then === 'warn' || penaltyAmountOk({ kind: rule.then, amount: rule.amount });
  const broken =
    (form.changeProcedure === 'power_off' && !positiveSeconds(form.changeOffS)) ||
    (changes.on && (!wholeAtLeastOne(changes.limit) || !penaltyOk(changes))) ||
    (stint.on &&
      (stint.limit === null || !positiveSeconds(stint.limit * 60) || !penaltyOk(stint))) ||
    (share.on && (!wholeAtLeastOne(share.limit) || share.limit > 100 || !penaltyOk(share)));
  if (broken) problems.push({ key: 'profiles.problem.change_rules' });
  return problems;
}

export function pitStopProblems(form: RaceForm): Problem[] {
  const problems: Problem[] = [];
  if (!positiveSeconds(form.pitMinStandS)) problems.push({ key: 'profiles.problem.pit_stand' });
  const counts = [...(form.pitMaxOn ? [form.pitMax] : []), ...(form.pitMinOn ? [form.pitMin] : [])];
  if (counts.some((count) => !wholeAtLeastOne(count))) {
    problems.push({ key: 'profiles.problem.pit_count' });
  }
  if (
    form.pitMaxOn &&
    form.pitMaxThen !== 'no_refuel' &&
    !penaltyAmountOk({ kind: form.pitMaxThen, amount: form.pitMaxAmount })
  ) {
    problems.push({ key: 'profiles.problem.penalty_amount' });
  }
  if (form.pitMinOn && !penaltyAmountOk({ kind: form.pitMinPenalty, amount: form.pitMinAmount })) {
    problems.push({ key: 'profiles.problem.penalty_amount' });
  }
  if (
    form.pitMaxOn &&
    form.pitMinOn &&
    wholeAtLeastOne(form.pitMax) &&
    wholeAtLeastOne(form.pitMin) &&
    (form.pitMin ?? 0) > (form.pitMax ?? 0)
  ) {
    problems.push({ key: 'profiles.problem.pit_min_above_max' });
  }
  return problems;
}
