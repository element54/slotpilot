import { describe, expect, it } from 'vitest';
import raceSchema from '../../../../schemas/slotpilot.race.v1.schema.json';
import {
  chooseMeeting,
  newRaceForm,
  raceFileFrom,
  raceFormFrom,
  raceProblems,
  type RaceFile,
} from './race';
import {
  fuelTireRows,
  RAIN_DRY_FACTOR,
  rainTiresShown,
  remindersFromText,
  remindersText,
  styleShown,
  tidyReminders,
} from './raceFuel';
import { raceFile } from './testFiles';

describe('tires and rain', () => {
  it('take the factor of rain tires the race schema states', () => {
    const factor = raceSchema.properties.tires.oneOf[1].properties!.rain_tires_dry_factor;
    expect(factor.minimum).toBe(RAIN_DRY_FACTOR.min);
    expect(factor.maximum).toBe(RAIN_DRY_FACTOR.max);
  });

  it('are off without their sections, also in a new profile', () => {
    const file = raceFileFrom(raceFormFrom(raceFile));
    expect(file.tires).toBeUndefined();
    expect(file.rain).toBeUndefined();
    expect(raceFileFrom(newRaceForm()).tires).toBeUndefined();
    expect(raceFileFrom(newRaceForm()).rain).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const sections: Pick<RaceFile, 'tires' | 'rain'>[] = [
      {
        tires: {
          wear_per_lap: 2,
          worn_level: 20,
          reminders: [30, 20, 10],
          change_s: 5,
          worn: { mode: 'rising_penalty', at_level_s: 0.2, at_zero_s: 1 },
          wrong_type_penalty_s: 1,
          rain_tires_dry_factor: 3,
          carry_between_heats: true,
        },
        rain: {
          random: { every_s: 300, chance: 20, shortest_s: 120, longest_s: 300 },
          warning_s: 30,
        },
      },
      {
        tires: {
          wear_per_lap: 3.5,
          worn_level: 0,
          reminders: [],
          change_s: 7.5,
          worn: { mode: 'penalty', penalty_s: 2 },
          wrong_type_penalty_s: 0,
          rain_tires_dry_factor: 1,
          carry_between_heats: false,
        },
        rain: { random: null, warning_s: 0 },
      },
      {
        tires: {
          wear_per_lap: 1,
          worn_level: 10,
          reminders: [15],
          change_s: 4,
          worn: { mode: 'laps_do_not_count' },
          wrong_type_penalty_s: 1,
          rain_tires_dry_factor: 3,
          carry_between_heats: true,
        },
      },
    ];
    for (const section of sections) {
      const file = raceFileFrom(raceFormFrom({ ...raceFile, ...section }));
      expect(file.tires).toEqual(section.tires);
      expect(file.rain).toEqual(section.rain);
    }
  });

  it('fill in the defaults of missing fields', () => {
    const file = raceFileFrom(raceFormFrom({ ...raceFile, tires: {}, rain: {} }));
    expect(file.tires?.wear_per_lap).toBe(2);
    expect(file.tires?.worn).toEqual({ mode: 'rising_penalty', at_level_s: 0.2, at_zero_s: 1 });
    expect(file.rain?.random).toEqual({
      every_s: 300,
      chance: 20,
      shortest_s: 120,
      longest_s: 300,
    });
  });

  it('report values out of range', () => {
    const form = raceFormFrom({ ...raceFile, tires: {}, rain: {} });
    form.tireWear = 0;
    form.tireRainDryFactor = 0.5;
    form.rainShortestMin = 6;
    const keys = raceProblems(form).map((problem) => problem.key);
    expect(keys).toEqual(
      expect.arrayContaining([
        'profiles.problem.tire_wear',
        'profiles.problem.tire_factor',
        'profiles.problem.rain_length',
      ]),
    );
  });
});

describe('tires in the rain tab', () => {
  it('are shown while tires and rain are both on', () => {
    const form = raceFormFrom(raceFile);
    expect(rainTiresShown(form)).toBe(false);
    form.rain = true;
    expect(rainTiresShown(form)).toBe(false);
    form.tires = true;
    expect(rainTiresShown(form)).toBe(true);
    form.rain = false;
    expect(rainTiresShown(form)).toBe(false);
  });

  it('are shown without rain while they have a problem, which would keep the form from saving', () => {
    const form = raceFormFrom({ ...raceFile, tires: {} });
    form.tireWrongTypeS = -1;
    expect(rainTiresShown(form)).toBe(true);
    form.tireWrongTypeS = 1;
    form.tireRainDryFactor = 0.5;
    expect(rainTiresShown(form)).toBe(true);
    form.tires = false;
    expect(rainTiresShown(form)).toBe(false);
  });
});

describe('driving style', () => {
  it('is off without its section, also in a new profile', () => {
    const form = raceFormFrom(raceFile);
    expect(form.styleFuel).toBe(false);
    expect(form.styleTires).toBe(false);
    expect(raceFileFrom(form).driving_style).toBeUndefined();
    expect(raceFileFrom(newRaceForm()).driving_style).toBeUndefined();
  });

  it('survives the form unchanged', () => {
    const styles: RaceFile['driving_style'][] = [
      {
        fuel: true,
        tires: false,
        reference: 'own_best',
        fast_factor: 1.5,
        slow_factor: 0.7,
        slow_percent: 20,
      },
      {
        fuel: false,
        tires: true,
        reference: 'fastest_of_all',
        fast_factor: 2,
        slow_factor: 0.5,
        slow_percent: 35,
      },
    ];
    for (const driving_style of styles) {
      const file = raceFileFrom(raceFormFrom({ ...raceFile, driving_style }));
      expect(file.driving_style).toEqual(driving_style);
    }
  });

  it('fills in the defaults of missing fields', () => {
    const file = raceFileFrom(raceFormFrom({ ...raceFile, driving_style: {} }));
    expect(file.driving_style).toEqual({
      fuel: true,
      tires: true,
      reference: 'own_best',
      fast_factor: 1.5,
      slow_factor: 0.7,
      slow_percent: 20,
    });
  });

  it('is left out when neither fuel nor tires follow it', () => {
    const form = raceFormFrom({ ...raceFile, driving_style: {} });
    form.styleFuel = false;
    form.styleTires = false;
    expect(raceFileFrom(form).driving_style).toBeUndefined();
  });

  it('reports values out of range only while on', () => {
    const form = raceFormFrom({ ...raceFile, driving_style: {} });
    form.styleFastFactor = 0;
    form.styleSlowFactor = 11;
    form.styleSlowPercent = 0;
    const keys = raceProblems(form).map((problem) => problem.key);
    expect(keys).toEqual(
      expect.arrayContaining([
        'profiles.problem.style_factor',
        'profiles.problem.style_slow_percent',
      ]),
    );
    form.styleFuel = false;
    form.styleTires = false;
    expect(raceProblems(form).map((problem) => problem.key)).not.toContain(
      'profiles.problem.style_factor',
    );
  });
});

describe('fuel', () => {
  it('is off without a fuel section', () => {
    const form = raceFormFrom(raceFile);
    expect(form.fuel).toBe(false);
    expect(raceFileFrom(form).fuel).toBeUndefined();
  });

  it('survives the form unchanged', () => {
    const fuels: RaceFile['fuel'][] = [
      {
        consumption_per_lap: 4.5,
        low_level: 15,
        reminders: [30, 7],
        refuel: { mode: 'rate', per_second: 12 },
        delay_s: 1.5,
        empty_tank: { mode: 'laps_do_not_count' },
        carry_between_heats: true,
      },
      {
        consumption_per_lap: 10,
        low_level: 20,
        reminders: [20, 10, 5],
        refuel: { mode: 'amount', amount: 40 },
        delay_s: 0,
        empty_tank: { mode: 'penalty', penalty_s: 3 },
        carry_between_heats: false,
      },
      {
        consumption_per_lap: 5,
        low_level: 0,
        reminders: [],
        refuel: { mode: 'full' },
        delay_s: 2,
        empty_tank: { mode: 'laps_do_not_count' },
        carry_between_heats: true,
      },
    ];
    for (const fuel of fuels) {
      const file = { ...raceFile, fuel };
      expect(raceFileFrom(raceFormFrom(file))).toEqual(raceFileFrom(raceFormFrom(file)));
      expect(raceFileFrom(raceFormFrom(file)).fuel).toEqual(fuel);
    }
  });

  it('fills in the defaults of missing fields', () => {
    const form = raceFormFrom({ ...raceFile, fuel: { consumption_per_lap: 5 } });
    expect(raceFileFrom(form).fuel).toEqual({
      consumption_per_lap: 5,
      low_level: 20,
      reminders: [20, 10, 5],
      refuel: { mode: 'rate', per_second: 15 },
      delay_s: 2,
      empty_tank: { mode: 'laps_do_not_count' },
      carry_between_heats: true,
    });
  });

  it('is on in a new profile', () => {
    expect(raceFileFrom(newRaceForm()).fuel).toEqual({
      consumption_per_lap: 2.5,
      low_level: 20,
      reminders: [20, 10, 5],
      refuel: { mode: 'rate', per_second: 15 },
      delay_s: 2,
      empty_tank: { mode: 'laps_do_not_count' },
      carry_between_heats: true,
    });
  });

  it('writes the reminders from the highest down and checks them', () => {
    const form = newRaceForm();
    form.name = 'fuel';
    expect(form.fuelReminders).toBe('20, 10, 5');
    form.fuelReminders = '5, 30';
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).fuel?.reminders).toEqual([30, 5]);
    form.fuelReminders = ' ';
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).fuel?.reminders).toEqual([]);
    for (const wrong of ['x', '0', '100', '7.5', '10, 10']) {
      form.fuelReminders = wrong;
      expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.fuel_reminders' }]);
    }
    form.fuel = false;
    expect(raceProblems(form)).toEqual([]);
  });

  it('shows the reminders of the file as a list', () => {
    const fuel = { consumption_per_lap: 3, reminders: [50, 25, 10] };
    expect(raceFormFrom({ ...raceFile, fuel }).fuelReminders).toBe('50, 25, 10');
    expect(raceFormFrom({ ...raceFile, fuel: { ...fuel, reminders: [] } }).fuelReminders).toBe('');
  });

  it('checks the numbers when switched on', () => {
    const form = raceFormFrom(raceFile);
    form.fuelConsumption = 0;
    expect(raceProblems(form)).toEqual([]);
    form.fuel = true;
    form.fuelLow = 101;
    form.fuelRate = 0;
    form.fuelDelayS = -1;
    form.fuelEmpty = 'penalty';
    form.fuelPenaltyS = null;
    expect(raceProblems(form).map((p) => p.key)).toEqual([
      'profiles.problem.fuel_consumption',
      'profiles.problem.fuel_low',
      'profiles.problem.fuel_refuel',
      'profiles.problem.fuel_delay',
      'profiles.problem.fuel_penalty',
    ]);
    form.fuelRefuel = 'amount';
    form.fuelAmount = 101;
    expect(raceProblems(form).map((p) => p.key)).toContain('profiles.problem.fuel_refuel');
  });
});

describe('reminder fields', () => {
  it('read whole percents separated by commas, spaces or semicolons', () => {
    expect(remindersFromText('50, 25, 10')).toEqual([50, 25, 10]);
    expect(remindersFromText('50,25,10')).toEqual([50, 25, 10]);
    expect(remindersFromText(' 50 25;10 ')).toEqual([50, 25, 10]);
    expect(remindersFromText('50 %, 25%')).toEqual([50, 25]);
    expect(remindersFromText('10, 30')).toEqual([10, 30]);
    expect(remindersFromText('1, 99')).toEqual([1, 99]);
  });

  it('read nothing as no reminders', () => {
    expect(remindersFromText('')).toEqual([]);
    expect(remindersFromText(' , ; ')).toEqual([]);
  });

  it('refuse text, levels out of 1 to 99, fractions and duplicates', () => {
    for (const wrong of ['x', '50, ab', '0', '100', '-5', '7.5', '10, 10', '1e1', '0x10']) {
      expect(remindersFromText(wrong)).toBeNull();
    }
  });

  it('write the levels as a list', () => {
    expect(remindersText([50, 25, 10])).toBe('50, 25, 10');
    expect(remindersText([])).toBe('');
  });

  it('tidy valid text, highest first, and leave other text alone', () => {
    expect(tidyReminders('10;50 25')).toBe('50, 25, 10');
    expect(tidyReminders(' ')).toBe('');
    expect(tidyReminders('10, x')).toBe('10, x');
  });

  it('report invalid tire reminders while tires are on', () => {
    const form = raceFormFrom({ ...raceFile, tires: {} });
    expect(form.tireReminders).toBe('30, 20, 10');
    form.tireReminders = '30, 30';
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.tire_reminders' }]);
    form.tireReminders = '15 30';
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).tires?.reminders).toEqual([30, 15]);
    form.tireReminders = 'x';
    form.tires = false;
    expect(raceProblems(form)).toEqual([]);
  });
});

describe('the fuel and tires table', () => {
  it('shows only the first row while fuel and tires are off', () => {
    const form = raceFormFrom(raceFile);
    expect(fuelTireRows(form)).toEqual(['consumption']);
  });

  it('shows every row while either is on, the carried row only in heats', () => {
    const form = raceFormFrom(raceFile);
    form.tires = true;
    const rows = ['consumption', 'reminders', 'level', 'pit', 'consequence', 'style'];
    expect(fuelTireRows(form)).toEqual(rows);
    form.tires = false;
    form.fuel = true;
    expect(fuelTireRows(form)).toEqual(rows);
    chooseMeeting(form, 'rotation');
    expect(fuelTireRows(form)).toEqual([
      'consumption',
      'reminders',
      'level',
      'pit',
      'consequence',
      'carried',
      'style',
    ]);
  });

  it('shows the driving style only when ticked in a column that is on', () => {
    const form = raceFormFrom(raceFile);
    expect(styleShown(form)).toBe(false);
    form.styleFuel = true;
    expect(styleShown(form)).toBe(false);
    form.fuel = true;
    expect(styleShown(form)).toBe(true);
    form.styleFuel = false;
    form.styleTires = true;
    expect(styleShown(form)).toBe(false);
    form.tires = true;
    expect(styleShown(form)).toBe(true);
  });

  it('shows the driving style while it has a problem, which would keep the form from saving', () => {
    const form = raceFormFrom(raceFile);
    form.styleFuel = true;
    form.styleFastFactor = 0;
    expect(styleShown(form)).toBe(true);
  });

  it('keeps every fuel, tire, driving style and pit stop field through the form', () => {
    const file: RaceFile = {
      ...raceFile,
      fuel: {
        consumption_per_lap: 3,
        low_level: 25,
        reminders: [50, 25, 10],
        refuel: { mode: 'amount', amount: 40 },
        delay_s: 1.5,
        empty_tank: { mode: 'penalty', penalty_s: 4 },
        carry_between_heats: false,
      },
      tires: {
        wear_per_lap: 2.5,
        worn_level: 10,
        reminders: [30, 15],
        change_s: 4,
        worn: { mode: 'rising_penalty', at_level_s: 0.5, at_zero_s: 2 },
        wrong_type_penalty_s: 1.5,
        rain_tires_dry_factor: 4,
        carry_between_heats: false,
      },
      driving_style: {
        fuel: true,
        tires: false,
        reference: 'fastest_of_all',
        fast_factor: 1.8,
        slow_factor: 0.6,
        slow_percent: 25,
      },
      pit_stops: {
        min_stand_s: 1.5,
        max: { stops: 3, then: { kind: 'penalty', penalty: { kind: 'laps', laps: 1 } } },
        min: { stops: 1, penalty: { kind: 'time', time_s: 10 } },
      },
    };
    const form = raceFormFrom(file);
    expect(form.fuelReminders).toBe('50, 25, 10');
    expect(form.tireReminders).toBe('30, 15');
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form)).toEqual(file);
  });
});
