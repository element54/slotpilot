import { describe, expect, it } from 'vitest';
import {
  allowsDriverChange,
  driverChangeLanes,
  isChangeDue,
  spaceBehindDialog,
  stopsRace,
} from './driverChange';
import { translate, type MessageKey, type Params } from './i18n';
import type { Lane, Snapshot, Standing } from './protocol';
import { driverRef } from './testDrivers';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const ada = driverRef(1, 'Ada Lind');
const ben = driverRef(2, 'Ben Roth');
const cem = driverRef(3, 'Cem Kaya');
const dora = driverRef(4, 'Dora Falk');

const lane = (more: Partial<Lane> = {}) =>
  ({ name: null, color: '#ff0000', driver: null, team: null, drivers: [], ...more }) as Lane;
const team = (more: Partial<Lane> = {}) =>
  lane({
    driver: ben,
    drivers: [ada, ben, cem],
    team: { id: 7, name: 'Racers' } as Lane['team'],
    ...more,
  });

const snapshot = (lanes: Lane[], more: object = {}, changes: Record<number, object> = {}) =>
  ({
    kind: 'race',
    state: 'running',
    start_lights: null,
    meeting: null,
    track: { lanes },
    // The leader first, not in the order of the lanes.
    standings: lanes
      .map((_, index) => ({ lane: index, next_change: changes[index] ?? null }) as Standing)
      .reverse(),
    ...more,
  }) as unknown as Snapshot;

describe('allowsDriverChange', () => {
  it('is so while a practice or race runs or is paused', () => {
    for (const kind of ['practice', 'race', 'mini']) {
      for (const state of ['running', 'paused']) {
        expect(allowsDriverChange(snapshot([], { kind, state })), `${kind} ${state}`).toBe(true);
      }
    }
    for (const state of ['setup', 'between_runs', 'metre_laps', 'over']) {
      expect(allowsDriverChange(snapshot([], { state })), state).toBe(false);
    }
  });

  it('is not so in qualifying, nor while the start lights count down', () => {
    expect(allowsDriverChange(snapshot([], { kind: 'qualifying' }))).toBe(false);
    const start_lights = { counting: true };
    expect(allowsDriverChange(snapshot([], { state: 'paused', start_lights }))).toBe(false);
  });
});

describe('driverChangeLanes', () => {
  it('has the lanes with a team in their order, with every driver in the order of the team', () => {
    const lanes = driverChangeLanes(
      snapshot([team(), lane({ driver: dora }), team({ driver: ada, color: '#00ff00' })]),
      t,
    );
    expect(lanes.map((row) => [row.lane, row.color, row.team])).toEqual([
      [0, '#ff0000', 'Racers'],
      [2, '#00ff00', 'Racers'],
    ]);
    expect(lanes[0].drivers.map(({ id, name, drives }) => [id, name, drives])).toEqual([
      [1, 'Ada Lind', false],
      [2, 'Ben Roth', true],
      [3, 'Cem Kaya', false],
    ]);
  });

  it('has none where nobody else could take over, or no change is allowed', () => {
    expect(driverChangeLanes(snapshot([team({ drivers: [ben] }), lane()]), t)).toEqual([]);
    expect(driverChangeLanes(snapshot([team()], { state: 'over' }), t)).toEqual([]);
  });

  it('calls drivers put together for the run by their lane: their names stand beside it', () => {
    const together = { id: null, name: 'Ada Lind / Ben Roth / Cem Kaya' } as Lane['team'];
    const named = (more: Partial<Lane>) =>
      driverChangeLanes(snapshot([team({ team: together, ...more })]), t)[0].team;
    expect(named({})).toBe('Lane 1');
    expect(named({ name: 'Inside' })).toBe('Inside');
  });

  it('tells namesakes apart', () => {
    const twin = driverRef(9, 'Ben Roth', { short_name: 'BR2' });
    const names = driverChangeLanes(snapshot([team({ drivers: [ben, twin] })]), t)[0].drivers;
    expect(names.map((driver) => driver.name)).toEqual(['Ben Roth (BEN)', 'Ben Roth (BR2)']);
  });

  it('says when a planned change comes and who takes over', () => {
    const planned = (in_ms: number) =>
      driverChangeLanes(snapshot([team()], {}, { 0: { driver: cem, in_ms } }), t)[0];
    const later = planned(125_000);
    expect(later.change).toEqual({ text: 'Change in 2:05: Cem Kaya', due: false });
    expect(later.drivers.map((driver) => driver.next)).toEqual([false, false, true]);
    expect(planned(0).change).toEqual({ text: 'Change now: Cem Kaya', due: true });
    expect(driverChangeLanes(snapshot([team()]), t)[0].change).toBeNull();
  });

  it('is due as soon as one lane waits for its change', () => {
    const rows = (in_ms: number) =>
      driverChangeLanes(
        snapshot(
          [team(), team()],
          {},
          { 0: { driver: cem, in_ms: 9_000 }, 1: { driver: cem, in_ms } },
        ),
        t,
      );
    expect(isChangeDue(rows(1_000))).toBe(false);
    expect(isChangeDue(rows(0))).toBe(true);
  });
});

describe('stopsRace', () => {
  const key = (more: object = {}) => ({
    key: ' ',
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    shiftKey: false,
    repeat: false,
    ...more,
  });

  it('is the space bar while a run can be paused, and only it', () => {
    expect(stopsRace(key(), snapshot([team()]))).toBe(true);
    expect(stopsRace(key({ key: 'Enter' }), snapshot([team()]))).toBe(false);
    expect(stopsRace(key({ key: 'Escape' }), snapshot([team()]))).toBe(false);
    expect(stopsRace(key({ key: '1' }), snapshot([team()]))).toBe(false);
    expect(stopsRace(key({ ctrlKey: true }), snapshot([team()]))).toBe(false);
    expect(stopsRace(key({ repeat: true }), snapshot([team()]))).toBe(false);
  });

  it('never resumes', () => {
    expect(stopsRace(key(), snapshot([team()], { state: 'paused' }))).toBe(false);
  });
});

describe('spaceBehindDialog', () => {
  const press = (tagName: string, more: object = {}) =>
    ({
      key: ' ',
      ctrlKey: false,
      metaKey: false,
      altKey: false,
      shiftKey: false,
      repeat: false,
      target: { tagName },
      ...more,
    }) as unknown as KeyboardEvent;

  it('stops the run, also with a button of the dialog in focus', () => {
    expect(spaceBehindDialog(press('DIV'), snapshot([team()]))).toBe('stop');
    expect(spaceBehindDialog(press('BUTTON'), snapshot([team()]))).toBe('stop');
  });

  it('presses no button once more while the run is paused or the key held down', () => {
    expect(spaceBehindDialog(press('BUTTON'), snapshot([team()], { state: 'paused' }))).toBe(
      'nothing',
    );
    expect(spaceBehindDialog(press('BUTTON', { repeat: true }), snapshot([team()]))).toBe(
      'nothing',
    );
  });

  it('stops the run from a field for a number too, which takes no space', () => {
    for (const field of [{ type: 'number' }, { type: 'text', inputMode: 'numeric' }]) {
      const target = { tagName: 'INPUT', ...field };
      expect(spaceBehindDialog(press('INPUT', { target }), snapshot([team()]))).toBe('stop');
    }
  });

  it('calls a countdown off', () => {
    const lights = { counting: true };
    expect(
      spaceBehindDialog(
        press('BUTTON'),
        snapshot([team()], { state: 'setup', start_lights: lights }),
      ),
    ).toBe('stop');
  });

  it('is left to the dialog where nothing can be stopped or resumed', () => {
    for (const state of ['between_runs', 'metre_laps', 'over']) {
      expect(spaceBehindDialog(press('BUTTON'), snapshot([team()], { state })), state).toBeNull();
    }
  });

  it('is left to a field being typed in, and in setup to the dialog; so is every other key', () => {
    expect(spaceBehindDialog(press('INPUT'), snapshot([team()]))).toBeNull();
    expect(spaceBehindDialog(press('BUTTON'), snapshot([team()], { state: 'setup' }))).toBeNull();
    expect(spaceBehindDialog(press('BUTTON', { key: 'Enter' }), snapshot([team()]))).toBeNull();
  });
});
