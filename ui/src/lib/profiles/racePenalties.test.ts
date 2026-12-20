import { describe, expect, it } from 'vitest';
import { raceFileFrom, raceFormFrom, raceProblems, type RaceFile } from './race';
import { raceFile } from './testFiles';

describe('penalties', () => {
  it('are left out while everything is as by default', () => {
    const form = raceFormFrom(raceFile);
    expect(form.penaltyCatalog).toEqual([]);
    expect(form.penaltyFalseStart).toBe('none');
    expect(raceFileFrom(form).penalties).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const penalties: RaceFile['penalties'] = {
      stop_and_go: { stand_s: 3, within_laps: 2, replacement_s: 15 },
      catalog: [
        { name: 'Pushing', penalty: { kind: 'time', time_s: 5 } },
        { name: 'Cutting', penalty: { kind: 'laps', laps: 1 } },
        { name: 'Unsafe release', penalty: { kind: 'stop_and_go' } },
        { name: 'Violence', penalty: { kind: 'disqualified' } },
      ],
      false_start: { kind: 'time', time_s: 10 },
      chaos: { kind: 'stop_and_go' },
    };
    expect(raceFileFrom(raceFormFrom({ ...raceFile, penalties })).penalties).toEqual(penalties);
  });

  it('fill in the stop-and-go defaults', () => {
    const form = raceFormFrom({ ...raceFile, penalties: { chaos: { kind: 'laps', laps: 1 } } });
    expect(raceFileFrom(form).penalties).toEqual({
      stop_and_go: { stand_s: 5, within_laps: 3, replacement_s: 20 },
      catalog: [],
      false_start: null,
      chaos: { kind: 'laps', laps: 1 },
    });
  });

  it('need names and amounts that take something', () => {
    const form = raceFormFrom(raceFile);
    form.penaltyCatalog = [
      { name: ' ', kind: 'stop_and_go', amount: null },
      { name: 'Cutting', kind: 'laps', amount: 0 },
    ];
    form.penaltyFalseStart = 'time';
    form.penaltyFalseStartAmount = 0;
    form.penaltyStandS = 0;
    form.penaltyWithinLaps = 1.5;
    expect(raceProblems(form).map((p) => p.key)).toEqual([
      'profiles.problem.penalty_stand',
      'profiles.problem.penalty_within',
      'profiles.problem.penalty_name',
      'profiles.problem.penalty_amount',
      'profiles.problem.penalty_amount',
    ]);
  });
});

describe('driver changes', () => {
  it('are left out while nothing is planned', () => {
    const form = raceFormFrom(raceFile);
    expect(form.changePlanOn).toBe(false);
    expect(raceFileFrom(form).driver_changes).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const driver_changes: RaceFile['driver_changes'] = { plan: { every_s: 900, warn_s: 30 } };
    const form = raceFormFrom({ ...raceFile, driver_changes });
    expect(form.changeEveryMin).toBe(15);
    expect(raceFileFrom(form).driver_changes).toEqual(driver_changes);
    const warnDefault = raceFormFrom({ ...raceFile, driver_changes: { plan: { every_s: 600 } } });
    expect(raceFileFrom(warnDefault).driver_changes).toEqual({
      plan: { every_s: 600, warn_s: 60 },
    });
  });

  it('keep the procedure and the rules', () => {
    const driver_changes: RaceFile['driver_changes'] = {
      procedure: { kind: 'power_off', off_s: 4 },
      min_changes: { changes: 2, then: { kind: 'warn' } },
      max_stint: {
        stint_s: 1_200,
        then: { kind: 'penalty', penalty: { kind: 'time', time_s: 30 } },
      },
      min_share: { percent: 25, then: { kind: 'penalty', penalty: { kind: 'disqualified' } } },
    };
    const form = raceFormFrom({ ...raceFile, driver_changes });
    expect(form.changeMaxStint).toEqual({ on: true, limit: 20, then: 'time', amount: 30 });
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).driver_changes).toEqual(driver_changes);
    const pit: RaceFile['driver_changes'] = {
      plan: { every_s: 600, warn_s: 60 },
      procedure: { kind: 'pit' },
    };
    expect(raceFileFrom(raceFormFrom({ ...raceFile, driver_changes: pit })).driver_changes).toEqual(
      pit,
    );
  });

  it('need valid limits for the rules', () => {
    const form = raceFormFrom(raceFile);
    form.changeMinShare = { on: true, limit: 101, then: 'warn', amount: null };
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_rules' }]);
    form.changeMinShare.limit = 50;
    form.changeProcedure = 'power_off';
    form.changeOffS = 0;
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_rules' }]);
    form.changeOffS = 3;
    form.changeMinChanges = { on: true, limit: 2, then: 'laps', amount: 0 };
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_rules' }]);
    form.changeMinChanges.amount = 1;
    expect(raceProblems(form)).toEqual([]);
  });

  it('need an interval longer than the warning', () => {
    const form = raceFormFrom(raceFile);
    form.changePlanOn = true;
    expect(raceProblems(form)).toEqual([]);
    form.changeEveryMin = 1;
    form.changeWarnS = 60;
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_plan' }]);
    form.changeWarnS = 0;
    expect(raceProblems(form)).toEqual([]);
    form.changeEveryMin = 0;
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_plan' }]);
  });
});

describe('pit stops', () => {
  it('are left out while everything is as by default', () => {
    const form = raceFormFrom(raceFile);
    expect(form.pitMinStandS).toBe(1);
    expect(form.pitMaxOn).toBe(false);
    expect(form.pitMinOn).toBe(false);
    expect(raceFileFrom(form).pit_stops).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const pit_stops: RaceFile['pit_stops'] = {
      min_stand_s: 2.5,
      max: { stops: 3, then: { kind: 'penalty', penalty: { kind: 'time', time_s: 10 } } },
      min: { stops: 1, penalty: { kind: 'disqualified' } },
    };
    expect(raceFileFrom(raceFormFrom({ ...raceFile, pit_stops })).pit_stops).toEqual(pit_stops);
    const noRefuel: RaceFile['pit_stops'] = {
      min_stand_s: 1,
      max: { stops: 2, then: { kind: 'no_refuel' } },
    };
    expect(raceFileFrom(raceFormFrom({ ...raceFile, pit_stops: noRefuel })).pit_stops).toEqual(
      noRefuel,
    );
  });

  it('need whole numbers, a minimum stand and no more required than allowed', () => {
    const form = raceFormFrom(raceFile);
    form.pitMinStandS = 0;
    form.pitMaxOn = true;
    form.pitMax = 1;
    form.pitMaxThen = 'laps';
    form.pitMaxAmount = 0;
    form.pitMinOn = true;
    form.pitMin = 2;
    expect(raceProblems(form).map((p) => p.key)).toEqual([
      'profiles.problem.pit_stand',
      'profiles.problem.penalty_amount',
      'profiles.problem.pit_min_above_max',
    ]);
    form.pitMinStandS = 1;
    form.pitMaxAmount = 1;
    form.pitMin = 0.5;
    expect(raceProblems(form).map((p) => p.key)).toEqual(['profiles.problem.pit_count']);
  });
});
