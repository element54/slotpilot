import { describe, expect, it } from 'vitest';
import { shownName, shownTeam, withPickNames } from './driverNames';

describe('the name shown', () => {
  it('has the year of birth only if the service gives it', () => {
    expect(shownName({ name: 'Jonas Keller' })).toBe('Jonas Keller');
    expect(shownName({ name: 'Jonas Keller', birth_year: 1987 })).toBe('Jonas Keller (1987)');
  });

  it('of drivers put together for a run is their names with their years', () => {
    const drivers = [{ name: 'Jonas Keller', birth_year: 1987 }, { name: 'Bea' }];
    expect(shownTeam({ id: null, name: 'Jonas Keller / Bea' }, drivers)).toBe(
      'Jonas Keller (1987) / Bea',
    );
    expect(shownTeam({ id: 4, name: 'Racers' }, drivers)).toBe('Racers');
    // A team of another installation keeps its name.
    expect(shownTeam({ id: null, name: 'Racers' }, drivers)).toBe('Racers');
    expect(shownTeam({ id: null, name: 'Racers' })).toBe('Racers');
  });
});

describe('the names to pick from', () => {
  const driver = (id: number, birth_date: string | null, short_name = 'KEL', name?: string) => ({
    id,
    name: name ?? 'Jonas Keller',
    short_name,
    birth_date,
  });
  const names = (...drivers: ReturnType<typeof driver>[]) =>
    withPickNames(drivers, 'de').map((d) => d.name);

  it('are the names alone while nobody shares one', () => {
    expect(names(driver(1, '1987-05-03'), driver(2, null, 'BEA', 'Bea'))).toEqual([
      'Jonas Keller',
      'Bea',
    ]);
  });

  it('of namesakes have the year of birth, or the short name without a date', () => {
    expect(names(driver(1, '1987-05-03'), driver(2, null, 'JKE', 'jonas  KELLER'))).toEqual([
      'Jonas Keller (1987)',
      'jonas  KELLER (JKE)',
    ]);
    expect(names(driver(1, '1987-05-03'), driver(2, '2001-11-30'))).toEqual([
      'Jonas Keller (1987)',
      'Jonas Keller (2001)',
    ]);
    expect(names(driver(1, null, 'JK1'), driver(2, null, 'JK2'))).toEqual([
      'Jonas Keller (JK1)',
      'Jonas Keller (JK2)',
    ]);
  });

  it('say more where that is not enough', () => {
    expect(names(driver(1, '1987-05-03', 'JK1'), driver(2, '1987-11-30', 'JK2'))).toEqual([
      'Jonas Keller (1987, JK1)',
      'Jonas Keller (1987, JK2)',
    ]);
    expect(names(driver(1, '1987-05-03'), driver(2, '1987-11-30'))).toEqual([
      'Jonas Keller (03.05.1987, KEL)',
      'Jonas Keller (30.11.1987, KEL)',
    ]);
    expect(names(driver(1, null), driver(2, null))).toEqual([
      'Jonas Keller (KEL, #1)',
      'Jonas Keller (KEL, #2)',
    ]);
  });

  it('take the year of a run or a result, which has no date', () => {
    const picked = withPickNames([
      { id: 1, name: 'Jonas', short_name: 'JON', birth_year: 1987 },
      { id: 2, name: 'Jonas', short_name: 'JON' },
    ]);
    expect(picked.map((d) => d.name)).toEqual(['Jonas (1987)', 'Jonas (JON)']);
  });
});
