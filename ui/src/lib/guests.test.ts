import { describe, expect, it, vi } from 'vitest';
import { ApiError, type Driver, type DriverInput } from './api';
import { latestBirthDate } from './birthDate';
import {
  asRegular,
  deleteEach,
  driverEntries,
  enterGuest,
  filterDrivers,
  guestShortName,
  nameList,
  namesakesOf,
  splitName,
  typedGuest,
} from './guests';
import { translate, type MessageKey, type Params } from './i18n';
import { withPickNames } from './driverNames';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const driver = (id: number, name: string, more: Partial<Driver> = {}): Driver => ({
  id,
  name,
  ...splitName(name),
  short_name: `D${id}X`,
  spoken_name: null,
  birth_date: null,
  photo: null,
  melody: null,
  preferred_car: null,
  connected: false,
  guest: false,
  ...more,
});

describe('driverEntries', () => {
  it('has the guests in a group of their own below the others', () => {
    const drivers = [driver(1, 'Pia', { guest: true }), driver(2, 'Anna'), driver(3, 'Bert')];
    expect(driverEntries(drivers, t, 'driver:')).toEqual([
      { value: 'driver:2', text: 'Anna', group: 'Drivers' },
      { value: 'driver:3', text: 'Bert', group: 'Drivers' },
      { value: 'driver:1', text: 'Pia', group: 'Guests' },
    ]);
  });
});

describe('splitName', () => {
  it('takes the last of several words as the last name', () => {
    expect(splitName('  Anna   Maria Berg ')).toEqual({
      first_name: 'Anna Maria',
      last_name: 'Berg',
    });
    expect(splitName('Pia')).toEqual({ first_name: 'Pia', last_name: null });
  });
});

describe('typedGuest', () => {
  const drivers = [
    driver(1, 'Jonas Keller', { birth_date: '1987-05-03' }),
    driver(2, 'Jonas Keller'),
  ];
  const picked = withPickNames(drivers, 'en');

  it('is the text in one line, also if drivers have the name', () => {
    expect(typedGuest('  Pia   Lang ', drivers, picked)).toBe('Pia Lang');
    expect(typedGuest('jonas keller', drivers, picked)).toBe('jonas keller');
  });

  it('is nobody for blank text or the mark of a list', () => {
    expect(typedGuest('  ', drivers, picked)).toBeNull();
    expect(typedGuest('Jonas Keller (1987)', drivers, picked)).toBeNull();
  });
});

describe('guestShortName', () => {
  it('is the one the form suggests, filled up where letters are missing', () => {
    expect(guestShortName('Al', [])).toBe('ALX');
    expect(guestShortName('Q', [])).toBe('QXX');
    expect(guestShortName('李', [])).toHaveLength(3);
    expect(guestShortName('!', [])).toBe('XXX');
  });

  it('is another where a driver has it, if there is one', () => {
    const first = guestShortName('Anna Berg', []);
    const taken = [first];
    for (let i = 0; i < 8; i++) {
      const next = guestShortName('Anna Berg', taken);
      expect(next).toMatch(/^[A-Z]{2}[A-Z2-9]$/);
      expect(taken).not.toContain(next);
      taken.push(next);
    }
    expect(guestShortName('Q', ['QXX'])).toBe('QX2');
  });

  it('is the usual one once all are taken', () => {
    const all = ['QXX', ...'23456789'.split('').map((digit) => `QX${digit}`)];
    expect(guestShortName('Q', all)).toBe('QXX');
  });
});

describe('namesakesOf', () => {
  it('tells what sets them apart, and who is in already', () => {
    const drivers = [
      driver(1, 'Jonas Keller', { birth_date: '1987-05-03' }),
      driver(2, 'jonas  keller', { guest: true }),
      driver(3, 'Pia'),
    ];
    expect(namesakesOf('Jonas Keller', drivers, [2], t, 'en')).toEqual([
      { id: 1, name: 'Jonas Keller (D1X)', detail: 'born May 3, 1987', taken: false },
      {
        id: 2,
        name: 'jonas  keller (D2X)',
        detail: 'no birth date · Guest · already in',
        taken: true,
      },
    ]);
  });
});

describe('enterGuest', () => {
  const api = (drivers: Driver[]) => ({
    drivers: vi.fn(() => Promise.resolve(drivers)),
    createDriver: vi.fn((input: DriverInput) =>
      Promise.resolve(driver(9, `${input.first_name} ${input.last_name ?? ''}`.trim(), {})),
    ),
  });
  const never = () => Promise.reject(new Error('not asked'));

  it('makes a guest of a name nobody has, without asking', async () => {
    const service = api([driver(1, 'Anna')]);
    const entered = await enterGuest(' Pia  Lang ', service, never);
    expect(service.createDriver).toHaveBeenCalledWith({
      first_name: 'Pia',
      last_name: 'Lang',
      short_name: 'LAN',
      spoken_name: null,
      birth_date: null,
      guest: true,
    });
    expect(entered?.driver.id).toBe(9);
    expect(entered?.drivers.map((known) => known.id)).toEqual([1, 9]);
  });

  it('takes the driver race control says it is', async () => {
    const service = api([driver(1, 'Anna')]);
    const entered = await enterGuest('anna', service, () => Promise.resolve({ driver: 1 }));
    expect(entered?.driver.id).toBe(1);
    expect(service.createDriver).not.toHaveBeenCalled();
  });

  it('makes a namesake with the birth date given', async () => {
    const service = api([driver(1, 'Anna')]);
    await enterGuest('Anna', service, () => Promise.resolve({ birth_date: '2001-11-30' }));
    expect(service.createDriver).toHaveBeenCalledWith(
      expect.objectContaining({ birth_date: '2001-11-30', guest: true }),
    );
  });

  it('does nothing if race control cancels, and passes a refusal on', async () => {
    const service = api([driver(1, 'Anna')]);
    expect(await enterGuest('Anna', service, () => Promise.resolve(null))).toBeNull();
    expect(service.createDriver).not.toHaveBeenCalled();
    service.createDriver.mockRejectedValue(new Error('refused'));
    await expect(enterGuest('Pia', service, never)).rejects.toThrow('refused');
  });
});

describe('the drivers page', () => {
  const drivers = [driver(1, 'Anna'), driver(2, 'Pia', { guest: true })];

  it('shows all, the regular drivers or the guests', () => {
    const ids = (filter: 'all' | 'regular' | 'guests') =>
      filterDrivers(drivers, filter).map((row) => row.id);
    expect([ids('all'), ids('regular'), ids('guests')]).toEqual([[1, 2], [1], [2]]);
  });

  it('makes a guest regular and changes nothing else', () => {
    const pia = driver(2, 'Pia Lang', { guest: true, spoken_name: 'Pi', birth_date: '2001-11-30' });
    expect(asRegular(pia)).toEqual({
      first_name: 'Pia',
      last_name: 'Lang',
      short_name: 'D2X',
      spoken_name: 'Pi',
      birth_date: '2001-11-30',
      guest: false,
    });
  });

  it('deletes the others where one cannot be, and tells which', async () => {
    const reason = new Error('busy');
    const gone = new ApiError('unknown_driver');
    const answers: Record<number, Error | undefined> = { 1: undefined, 2: reason, 3: gone };
    const result = await deleteEach(
      [1, 2, 3].map((id) => ({ id, name: `Guest ${id}` })),
      (id) => (answers[id] ? Promise.reject(answers[id]) : Promise.resolve()),
    );
    expect(result).toEqual({ gone: 2, left: ['Guest 2'], reason });
  });

  it('lists the first names of many', () => {
    const names = Array.from({ length: 12 }, (_, i) => `G${i}`);
    expect(nameList(names.slice(0, 2), t)).toBe('G0, G1');
    expect(nameList(names, t)).toBe('G0, G1, G2, G3, G4, G5, G6, G7, G8, G9 and 2 more');
  });
});

describe('latestBirthDate', () => {
  it('is today where the browser is', () => {
    expect(latestBirthDate(new Date(2026, 11, 3, 0, 5))).toBe('2026-12-03');
    expect(latestBirthDate(new Date(2026, 11, 3, 23, 55))).toBe('2026-12-03');
  });
});
