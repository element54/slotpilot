import { describe, expect, it } from 'vitest';
import type { Lamp } from './api';
import { translate } from './i18n';
import type { LightType } from './lamps';
import type { RaceFile } from './profiles';
import {
  darkLightsNotice,
  hardwareLights,
  howShown,
  modeHint,
  nextStartMode,
  nextStartOccasion,
  splitLights,
} from './startModes';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

/** Every lamp a light of each type may have, all wired. */
const ALL: Record<LightType, Lamp[]> = {
  f1: ['red_1', 'red_2', 'red_3', 'red_4', 'red_5', 'green', 'yellow'],
  traffic_light: ['red_1', 'green', 'yellow'],
  drag_tree: ['red_1', 'green', 'amber_1', 'amber_2', 'amber_3'],
};
const light = (type: LightType, lamps: Lamp[] = ALL[type]) => ({ type, lamps });

const due = { id: 'due', name: 'Due', start_lights: [light('f1'), light('traffic_light')] };
const board = { id: 'board', name: ' ', start_lights: [light('drag_tree')] };
const sim = { id: 'sim', name: 'Simulator', start_lights: [] };

const race = (start_lights: RaceFile['start_lights']): RaceFile =>
  ({ name: 'Sprint', start_lights }) as RaceFile;

describe('which start lights show a start mode', () => {
  it('shows a wired light its own start modes, a drag tree both drag modes', () => {
    expect(howShown(light('f1'), 'f1')).toBe('shown');
    expect(howShown(light('f1'), 'traffic_light')).toBe('dark');
    expect(howShown(light('f1'), 'drag_pro')).toBe('dark');
    expect(howShown(light('traffic_light'), 'traffic_light')).toBe('shown');
    expect(howShown(light('traffic_light'), 'f1')).toBe('dark');
    expect(howShown(light('drag_tree'), 'drag_sportsman')).toBe('shown');
    expect(howShown(light('drag_tree'), 'drag_pro')).toBe('shown');
    expect(howShown(light('drag_tree'), 'traffic_light')).toBe('dark');
  });

  it('shows every light with a green a start by race control and a Le Mans start', () => {
    for (const type of ['f1', 'traffic_light', 'drag_tree'] as const) {
      expect(howShown(light(type), 'race_control')).toBe('shown');
      expect(howShown(light(type), 'le_mans')).toBe('shown');
    }
  });

  it('leaves a light without green dark for race control and Le Mans', () => {
    expect(howShown(light('f1', ['red_1', 'red_2', 'yellow']), 'race_control')).toBe('dark');
    expect(howShown(light('drag_tree', ['amber_1', 'amber_2', 'amber_3']), 'le_mans')).toBe('dark');
    expect(howShown(light('traffic_light', []), 'race_control')).toBe('dark');
  });

  it('shows the five-light start with any red, as fewer reds are a light of its own', () => {
    expect(howShown(light('f1', ['red_1', 'red_2', 'red_3']), 'f1')).toBe('shown');
    expect(howShown(light('f1', ['red_2']), 'f1')).toBe('shown');
    // Only the start, by its green.
    expect(howShown(light('f1', ['green', 'yellow']), 'f1')).toBe('partly');
    expect(howShown(light('f1', ['yellow']), 'f1')).toBe('dark');
  });

  it('shows a traffic light whole only with red, yellow and green', () => {
    expect(howShown(light('traffic_light', ['red_1', 'green']), 'traffic_light')).toBe('partly');
    expect(howShown(light('traffic_light', ['red_1', 'yellow']), 'traffic_light')).toBe('partly');
    expect(howShown(light('traffic_light', ['yellow']), 'traffic_light')).toBe('partly');
    expect(howShown(light('traffic_light', []), 'traffic_light')).toBe('dark');
  });

  it('shows the Sportsman tree whole with all three ambers and green', () => {
    const tree = (lamps: Lamp[]) => howShown(light('drag_tree', lamps), 'drag_sportsman');
    expect(tree(['amber_1', 'amber_2', 'amber_3', 'green'])).toBe('shown');
    expect(tree(['amber_1', 'amber_3', 'green'])).toBe('partly');
    expect(tree(['amber_1', 'amber_2', 'amber_3'])).toBe('partly');
    // Its red shows only a false start.
    expect(tree(['red_1'])).toBe('dark');
  });

  it('shows the Pro tree whole with any amber and green, as they come on together', () => {
    const tree = (lamps: Lamp[]) => howShown(light('drag_tree', lamps), 'drag_pro');
    expect(tree(['amber_2', 'green'])).toBe('shown');
    expect(tree(['green', 'red_1'])).toBe('partly');
    expect(tree(['amber_1'])).toBe('partly');
    expect(tree(['red_1'])).toBe('dark');
  });

  it('numbers the lights over all devices in their order', () => {
    expect(hardwareLights([due, sim, board])).toEqual([
      { number: 1, type: 'f1', lamps: ALL.f1, device: 'Due' },
      { number: 2, type: 'traffic_light', lamps: ALL.traffic_light, device: 'Due' },
      { number: 3, type: 'drag_tree', lamps: ALL.drag_tree, device: 'board' },
    ]);
  });

  it('splits the lights into those that show a mode, in part and not', () => {
    const lights = hardwareLights([
      due,
      board,
      { id: 'leds', name: 'LEDs', start_lights: [light('drag_tree', ['amber_1', 'red_1'])] },
    ]);
    expect(splitLights('drag_pro', lights)).toEqual({
      shown: [lights[2]],
      partly: [lights[3]],
      dark: [lights[0], lights[1]],
    });
    expect(splitLights('le_mans', lights)).toEqual({
      shown: lights.slice(0, 3),
      partly: [],
      dark: [lights[3]],
    });
  });
});

describe('the hint beside a start mode', () => {
  it('names the lights that show it and those that stay dark', () => {
    expect(modeHint('f1', [due, board], t)).toBe(
      'Shown by: start light 1 (Five-light start lights, Due). ' +
        'Stays dark: start light 2 (Traffic light, Due), start light 3 (Drag tree, board).',
    );
    expect(modeHint('race_control', [due], t)).toBe(
      'Shown by: start light 1 (Five-light start lights, Due), start light 2 (Traffic light, Due).',
    );
    expect(modeHint('drag_sportsman', [due], t)).toBe(
      'Stays dark: start light 1 (Five-light start lights, Due), start light 2 (Traffic light, Due).',
    );
  });

  it('names the lights that show it only in part', () => {
    const partly = {
      id: 'box',
      name: 'Box',
      start_lights: [light('traffic_light', ['red_1', 'green'])],
    };
    expect(modeHint('traffic_light', [due, partly], t)).toBe(
      'Shown by: start light 2 (Traffic light, Due). ' +
        'Shown in part, as lamps are not wired: start light 3 (Traffic light, Box). ' +
        'Stays dark: start light 1 (Five-light start lights, Due).',
    );
  });

  it('leaves a light without green dark for race control', () => {
    const noGreen = { id: 'box', name: 'Box', start_lights: [light('f1', ['red_1'])] };
    expect(modeHint('race_control', [noGreen], t)).toBe(
      'Stays dark: start light 1 (Five-light start lights, Box).',
    );
  });

  it('says nothing without a start mode or without lights at the track', () => {
    expect(modeHint('none', [due], t)).toBeNull();
    expect(modeHint('f1', [sim], t)).toBeNull();
    expect(modeHint('f1', [], t)).toBeNull();
  });
});

describe('the start mode of the next start', () => {
  const snapshot = (kind: 'practice' | 'qualifying' | 'race' | 'mini', state = 'setup') => ({
    kind,
    state: state as 'setup',
    start_lights: null,
  });

  it('is asked for before a race, heat, qualifying run or mini race', () => {
    expect(nextStartOccasion(snapshot('race'))).toBe('race');
    expect(nextStartOccasion(snapshot('race', 'between_runs'))).toBe('race');
    expect(nextStartOccasion(snapshot('qualifying'))).toBe('qualifying');
    expect(nextStartOccasion(snapshot('mini'))).toBe('mini');
  });

  it('is not asked for in practice, during or after a run, nor while counting down', () => {
    expect(nextStartOccasion(snapshot('practice'))).toBeNull();
    expect(nextStartOccasion(snapshot('race', 'running'))).toBeNull();
    expect(nextStartOccasion(snapshot('race', 'paused'))).toBeNull();
    expect(nextStartOccasion(snapshot('race', 'over'))).toBeNull();
    expect(
      nextStartOccasion({
        ...snapshot('race'),
        start_lights: {
          mode: 'f1',
          counting: true,
          step: 1,
          red: 1,
          green: false,
          yellow: false,
          ambers: 0,
          false_starts: [],
        },
      }),
    ).toBeNull();
  });

  it('comes from the race profile for its occasion', () => {
    const lights = race({ race: 'drag_pro', qualifying: false });
    expect(nextStartMode('race', lights, {})).toBe('drag_pro');
    expect(nextStartMode('qualifying', lights, {})).toBe('none');
  });

  it('is the five-light start of the Control Unit’s own lights on one', () => {
    const lights = race({ race: 'drag_pro', qualifying: false });
    expect(nextStartMode('race', lights, {}, true)).toBe('f1');
    expect(nextStartMode('qualifying', lights, {}, true)).toBe('f1');
    expect(nextStartMode('mini', null, { start_lights: false }, true)).toBe('f1');
  });

  it('reads the race profile as files of every version have it', () => {
    expect(nextStartMode('race', race({ race: true }), {})).toBe('f1');
    expect(nextStartMode('qualifying', race({}), {})).toBe('f1');
    expect(nextStartMode('race', race(null), {})).toBe('none');
    expect(nextStartMode('race', race(undefined), {})).toBe('none');
  });

  it('is unknown before the race profile is read', () => {
    expect(nextStartMode('race', null, {})).toBeNull();
  });

  it('is the five-light start for a mini race with start lights', () => {
    expect(nextStartMode('mini', null, { start_lights: true })).toBe('f1');
    expect(nextStartMode('mini', null, { start_lights: false })).toBe('none');
    expect(nextStartMode('mini', null, {})).toBe('none');
  });
});

describe('the notice of lights that stay dark at the next start', () => {
  it('names the start mode and the lights that cannot show it', () => {
    expect(darkLightsNotice('traffic_light', [due, board], t)).toBe(
      'At the next start (Traffic light) these start lights stay dark: ' +
        'start light 1 (Five-light start lights, Due), start light 3 (Drag tree, board).',
    );
  });

  it('names a light that cannot show the green of a start by race control', () => {
    const noGreen = { id: 'box', name: 'Box', start_lights: [light('f1', ['red_1'])] };
    expect(darkLightsNotice('race_control', [due, noGreen], t)).toBe(
      'At the next start (Start by race control) these start lights stay dark: ' +
        'start light 3 (Five-light start lights, Box).',
    );
  });

  it('names the lights that show it only in part', () => {
    const partly = {
      id: 'box',
      name: 'Box',
      start_lights: [light('drag_tree', ['amber_1', 'green'])],
    };
    expect(darkLightsNotice('drag_sportsman', [board, partly], t)).toBe(
      'At the next start (Drag tree Sportsman) these start lights show it only in part, ' +
        'as lamps are not wired: start light 2 (Drag tree, Box).',
    );
    expect(darkLightsNotice('drag_sportsman', [due, partly], t)).toBe(
      'At the next start (Drag tree Sportsman) these start lights stay dark: ' +
        'start light 1 (Five-light start lights, Due), start light 2 (Traffic light, Due). ' +
        'These show it only in part, as lamps are not wired: start light 3 (Drag tree, Box).',
    );
  });

  it('says nothing when every light shows it, without a mode or one not known yet', () => {
    expect(darkLightsNotice('le_mans', [due, board], t)).toBeNull();
    expect(darkLightsNotice('none', [due], t)).toBeNull();
    expect(darkLightsNotice(null, [due], t)).toBeNull();
    expect(darkLightsNotice('f1', [sim], t)).toBeNull();
  });
});
