import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import RaceCommands from '../RaceCommands.svelte';
import { translate } from '../lib/i18n';
import type { Snapshot } from '../lib/protocol';
import ViewCommands from './ViewCommands.svelte';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const snapshot = (more: object = {}) =>
  ({
    kind: 'race',
    state: 'running',
    meeting: null,
    start_lights: null,
    chaos_switches: [],
    drivers_without_lane: [],
    weather: { rain: false, coming: null },
    track: { lanes: [] },
    ...more,
  }) as unknown as Snapshot;

const buttons = (body: string) =>
  [...body.matchAll(/<button[^>]*class="command command-([a-z_-]+)/g)].map((match) => match[1]);

const bar = (props: object) =>
  render(ViewCommands, {
    props: {
      snapshot: snapshot(),
      devices: [],
      recovery: false,
      error: null,
      send: () => {},
      t,
      ...props,
    },
  }).body;

const commands = (fold: object | null, more: object = {}) =>
  render(RaceCommands, {
    props: {
      snapshot: snapshot(more),
      devices: [],
      send: () => {},
      fold: fold && { open: false, elsewhere: [], ontoggle: () => {}, ...fold },
      t,
    },
  }).body;

describe("race control's buttons over a view", () => {
  it('are the pause and the way to the others during a run', () => {
    const body = bar({ folds: { elsewhere: [] } });
    expect(buttons(body)).toEqual(['pause', 'more']);
    expect(body).toContain('aria-expanded="false"');
    expect(body).toContain(t('action.controls'));
  });

  it('are all of them, the rain too, once brought out', () => {
    const body = commands({ open: true });
    expect(buttons(body)).toEqual(['pause', 'more', 'end', 'restart', 'discard', 'weather']);
    expect(body).toContain('aria-expanded="true"');
  });

  it("leave the phone's own buttons to it", () => {
    const elsewhere = ['pause', 'resume'];
    expect(buttons(commands({ elsewhere }))).toEqual(['more']);
    expect(buttons(commands({ elsewhere, open: true }, { state: 'paused' }))).toEqual([
      'more',
      'end',
      'restart',
      'discard',
      'weather',
    ]);
  });

  it('are all there where nothing folds, as on the race page', () => {
    expect(buttons(commands(null, { state: 'paused' }))).toEqual([
      'resume',
      'end',
      'restart',
      'discard',
      'weather',
    ]);
  });

  it('stand apart where some act on the heat under way and others on the whole race', () => {
    const heat = { round: 'heats', seats: [], driven: false };
    const meeting = { heats: [heat, heat], current_heat: 1 };
    const order = (body: string) =>
      [...body.matchAll(/class="(?:command command-([a-z_]+)|(apart))/g)].map((m) => m[1] ?? m[2]);
    expect(order(commands(null, { meeting }))).toEqual([
      'pause',
      'end_run',
      'discard_heat',
      'apart',
      'end',
      'restart',
      'discard',
      'weather',
    ]);
    expect(order(commands(null, { meeting, state: 'between_runs' }))).toEqual([
      'start',
      'apart',
      'end',
      'restart',
      'discard',
    ]);
    expect(order(commands({ open: false }, { meeting }))).not.toContain('apart');
    expect(order(commands(null, { meeting, state: 'over' }))).not.toContain('apart');
    expect(order(commands(null))).not.toContain('apart');
  });

  it('say that ending keeps the result', () => {
    expect(commands(null)).toContain(t('action.end_note'));
  });

  it('name the step after a section of a race day, also on the race page', () => {
    const sections = ['practice', 'qualifying'].map((kind) => ({ kind }));
    const evening = { id: 4, status: 'under_way', running: null, sections };
    const over = (current: number | null) => ({ state: 'over', evening: { ...evening, current } });
    const first = (body: string) =>
      /<button[^>]*command-back_to_setup[^>]*>([\s\S]*?)<\/button>/
        .exec(body)![1]
        .replace(/<[^>]*>/g, '')
        .trim();
    expect(first(bar({ snapshot: snapshot(over(1)) }))).toBe('Next: Qualifying');
    expect(first(commands(null, over(1)))).toBe('Next: Qualifying');
    expect(first(commands(null, over(null)))).toBe('Finish race day');
    expect(first(commands(null, { state: 'over' }))).toBe(t('action.back_to_setup'));
  });

  it('hand team cars to other drivers beside the pause, also while the others are folded', () => {
    const change = (due: boolean) =>
      bar({ folds: { elsewhere: [] }, driverChange: { due, onopen: () => {} } });
    expect(buttons(change(false))).toEqual(['pause', 'driver-change', 'more']);
    expect(change(false)).toContain(t('driver_change.open'));
    expect(change(false)).not.toContain(t('driver_change.due'));
    expect(change(true)).toContain(t('driver_change.due'));
    expect(buttons(bar({ folds: { elsewhere: [] } }))).not.toContain('driver-change');
  });

  it('open the metre laps first, while they are asked for', () => {
    const timeUp = snapshot({ state: 'metre_laps' });
    expect(buttons(bar({ snapshot: timeUp, onmetrelaps: () => {} }))[0]).toBe('metre-laps');
    expect(buttons(bar({ snapshot: timeUp }))).not.toContain('metre-laps');
  });

  it('note the positions between the heats, after the commands', () => {
    const between = snapshot({ state: 'between_runs' });
    const body = bar({ snapshot: between, onpositions: () => {} });
    expect(buttons(body).at(0)).toBe('start');
    expect(buttons(body).at(-1)).toBe('positions');
    expect(body).toContain(t('positions.open'));
    expect(buttons(bar({ snapshot: between }))).not.toContain('positions');
  });

  it('draw again in setup, after the start', () => {
    const setup = snapshot({ state: 'setup' });
    const body = bar({ snapshot: setup, ondraw: () => {} });
    expect(buttons(body)).toEqual(['start', 'draw']);
    expect(body).toContain(t('meeting.draw_again'));
    expect(buttons(bar({ snapshot: setup }))).toEqual(['start']);
  });

  describe('with the drivers to change', () => {
    const drivers = (...waiting: string[]) => ({ waiting, onopen: () => {} });
    const text = (body: string) =>
      /<button[^>]*command-drivers[^>]*>([\s\S]*?)<\/button>/
        .exec(body)![1]
        .replace(/<[^>]*>/g, ' ')
        .replace(/\s+/g, ' ')
        .trim();

    it('have a button for them beside the first, also while the others are folded', () => {
      const setup = snapshot({ state: 'setup' });
      expect(buttons(bar({ snapshot: setup, drivers: drivers() }))).toEqual(['start', 'drivers']);
      expect(buttons(bar({ folds: { elsewhere: [] }, drivers: drivers() }))).toEqual([
        'pause',
        'drivers',
        'more',
      ]);
      expect(buttons(bar({ snapshot: setup }))).toEqual(['start']);
    });

    it('say on it who waits for a lane', () => {
      expect(text(bar({ drivers: drivers() }))).toBe('Drivers');
      expect(text(bar({ drivers: drivers('Eva', 'Finn') }))).toBe('Drivers · 2 waiting Eva, Finn');
    });

    it('lead there from the notice that too many are chosen, and from no other', () => {
      const setup = (more: object) => ({
        snapshot: snapshot({ state: 'setup', ...more }),
        drivers: drivers('Eva'),
      });
      const left_out = { drivers_without_lane: [{ driver: { id: 5, name: 'Eva' }, team: null }] };
      expect(bar(setup(left_out))).toContain(t('drivers.change'));
      expect(bar({ ...setup(left_out), drivers: undefined })).not.toContain(t('drivers.change'));
      expect(bar(setup({ chaos_switches: [null] }))).not.toContain(t('drivers.change'));
    });

    it('are not there while a run waits to be recovered', () => {
      expect(bar({ recovery: true, drivers: drivers() })).not.toContain('command-drivers');
    });
  });
});
