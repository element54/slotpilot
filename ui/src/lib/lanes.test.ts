import { describe, expect, it } from 'vitest';
import { laneLabel, laneName, laneSpokenLabel, suggestShortName } from './lanes';
import type { Lane } from './protocol';

const lanes: Lane[] = [
  {
    name: 'Left',
    color: '#3b82f6',
    driver: null,
    car: null,
    refuel: 'start_finish',
    length_cm: null,
    scale: null,
    team: null,
    drivers: [],
  },
  {
    name: null,
    color: '#ef4444',
    driver: null,
    car: null,
    refuel: 'start_finish',
    length_cm: null,
    scale: null,
    team: null,
    drivers: [],
  },
];
const fallback = (number: number) => `Lane ${number}`;

describe('laneName', () => {
  it('uses the name from the track profile', () => {
    expect(laneName(lanes, 0, fallback)).toBe('Left');
  });

  it('falls back to the lane number, counting from 1', () => {
    expect(laneName(lanes, 1, fallback)).toBe('Lane 2');
    expect(laneName(lanes, 5, fallback)).toBe('Lane 6');
  });
});

describe('laneLabel', () => {
  it('shows the driver of the lane before the lane name', () => {
    const withDriver: Lane[] = [
      {
        ...lanes[0],
        driver: { id: 7, name: 'Anna Berg', short_name: 'BER', spoken_name: null, photo: null },
      },
      lanes[1],
    ];
    expect(laneLabel(withDriver, 0, fallback)).toBe('Anna Berg');
    expect(laneLabel(withDriver, 1, fallback)).toBe('Lane 2');
  });
});

describe('laneSpokenLabel', () => {
  it('says the spoken name of the driver, else the name, else the lane', () => {
    const driver = { id: 7, name: 'Jörg Öztürk', short_name: 'OEZ', photo: null };
    const withDrivers: Lane[] = [
      { ...lanes[0], driver: { ...driver, spoken_name: 'Jörg Östürk' } },
      { ...lanes[1], driver: { ...driver, spoken_name: null } },
    ];
    expect(laneSpokenLabel(withDrivers, 0, fallback)).toBe('Jörg Östürk');
    expect(laneSpokenLabel(withDrivers, 1, fallback)).toBe('Jörg Öztürk');
    expect(laneSpokenLabel(lanes, 1, fallback)).toBe('Lane 2');
  });
});

describe('suggestShortName', () => {
  it('takes three letters of the last name, like the service', () => {
    expect(suggestShortName('Max Verstappen')).toBe('VER');
    expect(suggestShortName('  lewis  ')).toBe('LEW');
    expect(suggestShortName('Jörg Öztürk')).toBe('ÖZT');
    expect(suggestShortName('Anna-Lena Li')).toBe('ANN');
    expect(suggestShortName("O'Neil")).toBe('ONE');
    expect(suggestShortName('Car 7')).toBe('CAR');
    expect(suggestShortName('Strauß')).toBe('STR');
    expect(suggestShortName('Weiß')).toBe('WEI');
  });

  it('suggests nothing for names that are too short', () => {
    expect(suggestShortName('Al')).toBeNull();
    expect(suggestShortName('')).toBeNull();
  });
});
