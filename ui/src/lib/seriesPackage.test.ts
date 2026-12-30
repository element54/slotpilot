import { describe, expect, it } from 'vitest';
import {
  choicesOf,
  clashes,
  conflictsOf,
  deletedOf,
  fittingChoices,
  lookalikes,
  matchGroups,
  matchProblem,
  mayLeaveOut,
  newChoices,
  nothingToDo,
  restOf,
  stepsFor,
  sumsDone,
  sumsOf,
  targetOf,
  withMatch,
} from './seriesPackage';
import {
  driverHere,
  packageContent,
  packageItem,
  packagePreview,
  unknown,
} from './testSeriesPackage';

describe('who of the package is who here', () => {
  const content = packageContent({
    drivers: [unknown('a', 1, [1]), unknown('b', null), unknown('c', 'open', [1, 2])],
  });
  const [a, b, c] = content.drivers;

  it('is only asked if somebody is not known', () => {
    expect(stepsFor(packageContent())).toEqual(['file', 'preview']);
    expect(stepsFor(content)).toEqual(['file', 'match', 'preview']);
    expect(stepsFor(packageContent({ teams: [unknown('t', null)] }))).toContain('match');
  });

  it('is as suggested until chosen, and open where nobody can tell', () => {
    const choices = newChoices();
    expect([a, b, c].map((item) => targetOf(choices, 'drivers', item))).toEqual([
      1,
      null,
      undefined,
    ]);
    expect(matchProblem(content, choices)).toEqual({ open: 1, kind: 'drivers', twice: false });
    const more = { ...content, cars: [unknown('k', 'open')] };
    expect(matchProblem(more, choices)).toEqual({ open: 2, kind: null, twice: false });
    const chosen = withMatch(withMatch(choices, 'drivers', 'a', null), 'drivers', 'c', 2);
    expect(targetOf(chosen, 'drivers', a)).toBeNull();
    expect(matchProblem(content, chosen)).toBeNull();
  });

  it('keeps everybody in their group whatever is chosen', () => {
    const groups = { open: [c], found: [a], alike: [], fresh: [b] };
    expect(matchGroups([c, b, a], () => [])).toEqual(groups);
    expect(matchGroups(content.drivers, () => [1])).toEqual({ ...groups, alike: [b], fresh: [] });
  });

  it('may be somebody spelled in another way, or born on the same day', () => {
    const here = (name: string, birth_date: string | null = null) => ({ id: 1, name, birth_date });
    const close = (name: string, one: ReturnType<typeof here>, birth_date?: string) =>
      lookalikes({ ...b, name, traits: { birth_date } }, [one]).length > 0;
    expect(close('Elena Ricci', here('Elena Rizzi'))).toBe(true);
    expect(close('Jörg Müller', here('Mueller, Jorg'))).toBe(true);
    expect(close('Jonas Brandt', here('Jonas Brandt', '1966-02-01'), '1990-07-02')).toBe(true);
    expect(close('Lena Ricci', here('Helena Rizzi-Maier', '1979-11-23'), '1979-11-23')).toBe(true);
    expect(close('Elena Ricci', here('Greta Holm'))).toBe(false);
    expect(close('GT 1', here('GT 2'))).toBe(false);
    // Nobody is like another only because neither has a birth date.
    expect(close('Tom', here('Mia'))).toBe(false);
  });

  it('is nobody twice, but any number may be new', () => {
    const twice = withMatch(newChoices(), 'drivers', 'c', 1);
    expect(clashes(twice, 'drivers', content.drivers)).toEqual(
      new Map([
        ['a', ['Name c']],
        ['c', ['Name a']],
      ]),
    );
    expect(matchProblem(content, twice)).toEqual({ open: 0, kind: null, twice: true });
    const fresh = withMatch(newChoices(), 'drivers', 'c', null);
    expect(clashes(fresh, 'drivers', content.drivers).size).toBe(0);
  });

  it('is sent as shown, also where it was only suggested', () => {
    const choices = {
      ...withMatch(newChoices(), 'drivers', 'c', 2),
      conflicts: { x: 'there' as const },
      leaveOut: ['y'],
    };
    expect(choicesOf(content, choices)).toEqual({
      drivers: { a: 1, b: null, c: 2 },
      cars: {},
      teams: {},
      conflicts: { x: 'there' },
      leave_out: ['y'],
      take_deleted: [],
    });
  });

  it('drops what was chosen for somebody who is another one now', () => {
    const before = { ...newChoices(), conflicts: { a: 'here' as const, x: 'here' as const } };
    expect(withMatch(before, 'drivers', 'a', 2).conflicts).toEqual({ x: 'here' });
  });

  it('drops choices for who is known by now and of who is gone here', () => {
    let choices = withMatch(newChoices(), 'drivers', 'a', 1);
    choices = withMatch(withMatch(choices, 'drivers', 'b', 9), 'drivers', 'c', null);
    const now = packageContent({ drivers: [b, c] });
    const here = { drivers: [driverHere(1)], cars: [], teams: [] };
    expect(fittingChoices(choices, now, here).matches.drivers).toEqual({ c: null });
  });
});

describe('the preview', () => {
  const preview = packagePreview({
    days: [
      packageItem('d1', 'unchanged'),
      packageItem('d2', 'new'),
      packageItem('d3', 'new', { taken: false }),
      packageItem('d4', 'kept', { reason: 'driven_here' }),
    ],
    results: [packageItem('r1', 'new')],
    drivers: [
      packageItem('a', 'conflict', { taken: true }),
      packageItem('b', 'new', { required: true }),
      packageItem('c', 'deleted', { taken: false }),
      packageItem('e', 'deleted', { taken: true }),
      packageItem('f', 'updated'),
    ],
  });

  it('puts what needs a decision before the rest', () => {
    expect(conflictsOf(preview).map(({ item }) => item.uuid)).toEqual(['a']);
    expect(deletedOf(preview).map(({ item }) => item.uuid)).toEqual(['c', 'e']);
    const rest = restOf(preview);
    expect(rest.map(({ kind }) => kind)).toEqual(['days', 'results', 'drivers']);
    expect(rest[0]).toMatchObject({ fresh: 1, leftOut: 1, kept: 1, updated: 0, unchanged: 1 });
    expect(rest[0].items.map(({ uuid }) => uuid)).toEqual(['d2', 'd3', 'd4']);
    expect(rest[2].items.map(({ uuid }) => uuid)).toEqual(['b', 'f']);
  });

  it('counts what is new afterwards, with who comes back, once each', () => {
    expect(sumsOf(preview)).toEqual({
      fresh: { days: 1, results: 1, drivers: 2 },
      updated: 1,
      conflicts: 1,
    });
    expect(nothingToDo(sumsOf(packagePreview()))).toBe(true);
    expect(nothingToDo(sumsOf(preview))).toBe(false);
  });

  it('lets out only what is new and nothing else needs', () => {
    const may = (kind: 'days' | 'results' | 'drivers', index: number) =>
      mayLeaveOut({ kind, item: preview[kind][index] });
    expect(may('days', 1)).toBe(true);
    expect(may('days', 0)).toBe(false);
    expect(may('drivers', 1)).toBe(false);
    // They go with their race day.
    expect(may('results', 0)).toBe(false);
  });

  it('sums up an import made', () => {
    const tally = { new: 2, updated: 1, unchanged: 0, kept: 0, left_out: 0 };
    expect(sumsDone({ days: tally, drivers: { ...tally, new: 0 } })).toEqual({
      fresh: { days: 2 },
      updated: 2,
      conflicts: 0,
    });
  });
});
