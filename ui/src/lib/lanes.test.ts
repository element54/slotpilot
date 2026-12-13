import { describe, expect, it } from 'vitest';
import { translate, type MessageKey, type Params } from './i18n';
import {
  laneLabel,
  laneName,
  laneNumber,
  laneShown,
  laneSpokenLabel,
  suggestShortName,
} from './lanes';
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
const t = (key: MessageKey, params?: Params) => translate('en', key, params);

describe('laneNumber', () => {
  it('names a lane by its number', () => {
    expect(laneNumber(t, 3)).toBe('Lane 3');
  });
});

describe('laneShown', () => {
  it('shows a lane chosen, every lane without a choice, and the whole race', () => {
    expect(laneShown(1, [0, 1])).toBe(true);
    expect(laneShown(2, [0, 1])).toBe(false);
    expect(laneShown(2, null)).toBe(true);
    expect(laneShown(null, [0])).toBe(true);
  });
});

describe('laneName', () => {
  it('uses the name from the track profile', () => {
    expect(laneName(lanes, 0, t)).toBe('Left');
  });

  it('falls back to the lane number, counting from 1', () => {
    expect(laneName(lanes, 1, t)).toBe('Lane 2');
    expect(laneName(lanes, 5, t)).toBe('Lane 6');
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
    expect(laneLabel(withDriver, 0, t)).toBe('Anna Berg');
    expect(laneLabel(withDriver, 1, t)).toBe('Lane 2');
  });
});

describe('laneSpokenLabel', () => {
  it('says the spoken name of the driver, else the name, else the lane', () => {
    const driver = { id: 7, name: 'Jörg Öztürk', short_name: 'OEZ', photo: null };
    const withDrivers: Lane[] = [
      { ...lanes[0], driver: { ...driver, spoken_name: 'Jörg Östürk' } },
      { ...lanes[1], driver: { ...driver, spoken_name: null } },
    ];
    expect(laneSpokenLabel(withDrivers, 0, t)).toBe('Jörg Östürk');
    expect(laneSpokenLabel(withDrivers, 1, t)).toBe('Jörg Öztürk');
    expect(laneSpokenLabel(lanes, 1, t)).toBe('Lane 2');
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
