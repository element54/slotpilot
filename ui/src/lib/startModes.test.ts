import { describe, expect, it } from 'vitest';
import { translate } from './i18n';
import type { RaceFile } from './profiles';
import {
  darkLightsNotice,
  hardwareLights,
  modeHint,
  nextStartMode,
  nextStartOccasion,
  showsMode,
  splitLights,
} from './startModes';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const due = { id: 'due', name: 'Due', start_lights: ['f1' as const, 'traffic_light' as const] };
const board = { id: 'board', name: ' ', start_lights: ['drag_tree' as const] };
const sim = { id: 'sim', name: 'Simulator', start_lights: [] };

const race = (start_lights: RaceFile['start_lights']): RaceFile =>
  ({ name: 'Sprint', start_lights }) as RaceFile;

describe('which start lights show a start mode', () => {
  it('shows a light its own start modes, a drag tree both drag modes', () => {
    expect(showsMode('f1', 'f1')).toBe(true);
    expect(showsMode('f1', 'traffic_light')).toBe(false);
    expect(showsMode('f1', 'drag_pro')).toBe(false);
    expect(showsMode('traffic_light', 'traffic_light')).toBe(true);
    expect(showsMode('traffic_light', 'f1')).toBe(false);
    expect(showsMode('drag_tree', 'drag_sportsman')).toBe(true);
    expect(showsMode('drag_tree', 'drag_pro')).toBe(true);
    expect(showsMode('drag_tree', 'traffic_light')).toBe(false);
  });

  it('shows every light a start by race control and a Le Mans start', () => {
    for (const type of ['f1', 'traffic_light', 'drag_tree'] as const) {
      expect(showsMode(type, 'race_control')).toBe(true);
      expect(showsMode(type, 'le_mans')).toBe(true);
    }
  });

  it('numbers the lights over all devices in their order', () => {
    expect(hardwareLights([due, sim, board])).toEqual([
      { number: 1, type: 'f1', device: 'Due' },
      { number: 2, type: 'traffic_light', device: 'Due' },
      { number: 3, type: 'drag_tree', device: 'board' },
    ]);
  });

  it('splits the lights into those that show a mode and those that stay dark', () => {
    const lights = hardwareLights([due, board]);
    expect(splitLights('drag_pro', lights)).toEqual({
      shown: [lights[2]],
      dark: [lights[0], lights[1]],
    });
    expect(splitLights('le_mans', lights)).toEqual({ shown: lights, dark: [] });
  });
});

describe('the hint beside a start mode', () => {
  it('names the lights that show it and those that stay dark', () => {
    expect(modeHint('f1', [due, board], t)).toBe(
      'Shown by: start light 1 (Formula 1 lights, Due). ' +
        'Stays dark: start light 2 (Traffic light, Due), start light 3 (Drag tree, board).',
    );
    expect(modeHint('race_control', [due], t)).toBe(
      'Shown by: start light 1 (Formula 1 lights, Due), start light 2 (Traffic light, Due).',
    );
    expect(modeHint('drag_sportsman', [due], t)).toBe(
      'Stays dark: start light 1 (Formula 1 lights, Due), start light 2 (Traffic light, Due).',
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

  it('reads the race profile as files of every version have it', () => {
    expect(nextStartMode('race', race({ race: true }), {})).toBe('f1');
    expect(nextStartMode('qualifying', race({}), {})).toBe('f1');
    expect(nextStartMode('race', race(null), {})).toBe('none');
    expect(nextStartMode('race', race(undefined), {})).toBe('none');
  });

  it('is unknown before the race profile is read', () => {
    expect(nextStartMode('race', null, {})).toBeNull();
  });

  it('is Formula 1 for a mini race with start lights', () => {
    expect(nextStartMode('mini', null, { start_lights: true })).toBe('f1');
    expect(nextStartMode('mini', null, { start_lights: false })).toBe('none');
    expect(nextStartMode('mini', null, {})).toBe('none');
  });
});

describe('the notice of lights that stay dark at the next start', () => {
  it('names the start mode and the lights that cannot show it', () => {
    expect(darkLightsNotice('traffic_light', [due, board], t)).toBe(
      'At the next start (Traffic light) these start lights stay dark: ' +
        'start light 1 (Formula 1 lights, Due), start light 3 (Drag tree, board).',
    );
  });

  it('says nothing when every light shows it, without a mode or one not known yet', () => {
    expect(darkLightsNotice('le_mans', [due, board], t)).toBeNull();
    expect(darkLightsNotice('none', [due], t)).toBeNull();
    expect(darkLightsNotice(null, [due], t)).toBeNull();
    expect(darkLightsNotice('f1', [sim], t)).toBeNull();
  });
});
