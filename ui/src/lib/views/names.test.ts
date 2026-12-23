import { describe, expect, it } from 'vitest';
import { translate } from '../i18n';
import type { Entrant, Lane, PodiumEntry, Snapshot } from '../protocol';
import { driverRef } from '../testDrivers';
import {
  anyLastName,
  driverViewName,
  entrantViewName,
  entryViewName,
  laneViewName,
  lineFit,
  pieceCut,
  runDrivers,
  showsLast,
} from './names';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

/** What stands alone for each of `names` in a run of them all. */
const alone = (...names: string[]) => {
  const drivers = names.map((name, id) => driverRef(id, name));
  return drivers.map((driver) => driverViewName(driver, drivers).alone);
};

describe('a name that stands alone', () => {
  it('is the first name while nobody else has it', () => {
    expect(alone('Max Maier', 'Anna Berg', 'Cleo')).toEqual(['Max', 'Anna', 'Cleo']);
  });

  it('gets the initial of the last name where two share the first name', () => {
    expect(alone('Max Maier', 'max Berg', 'Anna Berg')).toEqual(['Max M.', 'max B.', 'Anna']);
    expect(alone('Max Maier', 'Max')).toEqual(['Max M.', 'Max']);
  });

  it('gets as many letters as it takes to tell them apart', () => {
    expect(alone('Max Maier', 'Max Müller', 'Max Berg')).toEqual(['Max Ma.', 'Max Mü.', 'Max B.']);
    expect(alone('Max Schmidt', 'Max Schmitz')).toEqual(['Max Schmidt', 'Max Schmitz']);
    expect(alone('Max Mai', 'Max Maierhofer')).toEqual(['Max Mai', 'Max Maie.']);
  });

  it('keeps a last name whole that a dot would not shorten', () => {
    expect(alone('Guest 1', 'Guest 2')).toEqual(['Guest 1', 'Guest 2']);
    expect(alone('Max Li', 'Max Berg')).toEqual(['Max Li', 'Max B.']);
  });

  it('is the same driver on a lane and in the plan', () => {
    const max = driverRef(1, 'Max Maier');
    expect(driverViewName(max, [max, { ...max }]).alone).toBe('Max');
  });
});

describe('drivers of the same name', () => {
  const jonas = driverRef(1, 'Jonas Keller', { birth_year: 1987 });
  const other = driverRef(2, 'jonas keller');

  it('carry the year of birth of whom it is known, apart from the letters', () => {
    const run = [jonas, other];
    expect(driverViewName(jonas, run)).toEqual({
      first: 'Jonas',
      last: 'Keller',
      alone: 'Jonas',
      year: 1987,
    });
    expect(driverViewName(other, run)).toEqual({ first: 'jonas', last: 'keller', alone: 'jonas' });
  });

  it('still get letters against others of the first name', () => {
    const run = [jonas, other, driverRef(3, 'Jonas Berg')];
    expect(run.map((driver) => driverViewName(driver, run).alone)).toEqual([
      'Jonas K.',
      'jonas k.',
      'Jonas B.',
    ]);
  });

  it('in a team put together show it in the name of the team', () => {
    const team = {
      id: null,
      name: 'Jonas Keller / Bea',
      short_name: 'J/B',
      spoken_name: null,
      melody: null,
    };
    const drivers = [jonas, driverRef(4, 'Bea')];
    const entrant = { driver: jonas, car: null, team, drivers } as Entrant;
    expect(entrantViewName(entrant, drivers).first).toBe('Jonas Keller (1987) / Bea');
  });
});

describe('names of lanes, entrants and classified entries', () => {
  const lane = (driver: Lane['driver'], drivers: Lane['drivers'] = []) =>
    ({ name: null, driver, drivers }) as Lane;
  const max = driverRef(1, 'Max Maier');
  const other = driverRef(2, 'Max Berg');
  const snapshot = {
    track: { lanes: [lane(max), lane(null)] },
    meeting: {
      entrants: [
        { driver: max, drivers: [] },
        { driver: other, drivers: [] },
      ],
    },
  } as unknown as Snapshot;

  it('take the first and last name apart, with every driver of the run in mind', () => {
    expect(laneViewName(snapshot, 0, t)).toEqual({ first: 'Max', last: 'Maier', alone: 'Max M.' });
    expect(laneViewName({ ...snapshot, meeting: null }, 0, t).alone).toBe('Max');
    expect(runDrivers(snapshot).map((driver) => driver.id)).toEqual([1, 1, 2]);
  });

  it('of a lane without a driver are the lane’s', () => {
    expect(laneViewName(snapshot, 1, t)).toEqual({
      first: 'Lane 2',
      last: null,
      alone: 'Lane 2',
    });
  });

  it('of a team are one piece', () => {
    const team = { id: null, name: 'Blue Sky', short_name: 'BLU', spoken_name: null, melody: null };
    const entrant: Entrant = { driver: max, car: null, team, drivers: [max, other] };
    const piece = { first: 'Blue Sky', last: null, alone: 'Blue Sky' };
    expect(entrantViewName(entrant, [])).toEqual(piece);
    expect(entrantViewName({ ...entrant, team: null }, []).last).toBe('Maier');
    const entry = { driver: max, team: 'Blue Sky', lane: 0 } as PodiumEntry;
    expect(entryViewName(entry, [], t)).toEqual(piece);
    expect(entryViewName({ ...entry, team: null }, [], t).first).toBe('Max');
    expect(entryViewName({ ...entry, team: null, driver: null }, [], t).first).toBe('Lane 1');
  });

  it('keep the second line if one of the shown lanes needs it', () => {
    expect(anyLastName(snapshot, [0, 1])).toBe(true);
    expect(anyLastName(snapshot, [1])).toBe(false);
  });
});

describe('how a name fits', () => {
  it('leaves the last name out where it would be too small or has no line', () => {
    expect(showsLast(24, 2)).toBe(true);
    expect(showsLast(24, 1)).toBe(false);
    expect(showsLast(15, 2)).toBe(false);
  });

  it('shrinks a line to its room, down to a least size', () => {
    expect(lineFit(90, 100)).toEqual({ share: 1, wrap: false });
    expect(lineFit(125, 100)).toEqual({ share: 0.796, wrap: false });
    expect(lineFit(500, 100)).toEqual({ share: 0.55, wrap: false });
    expect(lineFit(500, 100, false, 0.1).share).toBeCloseTo(0.199);
    expect(lineFit(0, 100).share).toBe(1);
  });

  it('puts a long name in one piece on two lines', () => {
    expect(lineFit(125, 100, true)).toEqual({ share: 0.796, wrap: false });
    expect(lineFit(300, 100, true).wrap).toBe(true);
    expect(pieceCut(180, 100)).toBe(false);
    expect(pieceCut(200, 100)).toBe(true);
  });
});
