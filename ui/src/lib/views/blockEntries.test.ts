import { describe, expect, it } from 'vitest';
import { isValidId } from '../appearance/validate';
import {
  blockEntries,
  blockEntry,
  blockGroupIds,
  isBlockType,
  isBuiltinBlockType,
  pluginBlockType,
} from './blockEntries';
import { presentVariants, starterLayout } from '../blockLayouts/format';
import { languages } from '../i18n';
import { settingsFit } from './directory';

describe('the types of blocks', () => {
  it('names a block built in by a plain name', () => {
    for (const type of ['clock', 'lane-cards', 'a', 'x'.repeat(40)]) {
      expect(isBuiltinBlockType(type), type).toBe(true);
      expect(pluginBlockType(type), type).toBeNull();
      expect(isBlockType(type), type).toBe(true);
    }
    for (const type of ['', 'Clock', '3d', '-clock', 'lane_cards', 'x'.repeat(41), 'club.wind']) {
      expect(isBuiltinBlockType(type), type).toBe(false);
    }
  });

  it("names a plugin's block by the plugin's id and a name, apart by a dot", () => {
    expect(pluginBlockType('club/weather.wind')).toEqual({ plugin: 'club/weather', name: 'wind' });
    // A package's id may start with a digit, as the service takes it.
    expect(isValidId('3d-board')).toBe(true);
    expect(pluginBlockType('3d-board/board.wind')).toEqual({
      plugin: '3d-board/board',
      name: 'wind',
    });
    expect(pluginBlockType('club/a.2nd-wind')).toEqual({ plugin: 'club/a', name: '2nd-wind' });
    expect(pluginBlockType(`${'p'.repeat(40)}/${'q'.repeat(40)}.${'n'.repeat(40)}`)).not.toBeNull();
    expect(isBlockType('3d-board/board.wind')).toBe(true);
    expect(isBuiltinBlockType('3d-board/board.wind')).toBe(false);
  });

  it('takes no other form', () => {
    const others = [
      'club.wind',
      'club/a.',
      '.wind',
      '/a.wind',
      'club/.wind',
      'club/a/b.wind',
      'club/a.wind.more',
      '-club/a.wind',
      'club/-a.wind',
      'Club/a.wind',
      'club/a.Wind',
      'club/a.-wind',
      'club/a.wi_nd',
      `${'p'.repeat(41)}/a.wind`,
      `club/a.${'n'.repeat(41)}`,
      'club/a..wind',
    ];
    for (const type of others) {
      expect(pluginBlockType(type), type).toBeNull();
      expect(isBlockType(type), type).toBe(false);
    }
    for (const type of [undefined, null, 3, {}]) expect(isBlockType(type)).toBe(false);
  });
});

describe('the directory of the blocks', () => {
  it('knows no type it has no entry for', () => {
    expect(blockEntry('no-such-block')).toBeNull();
    expect(blockEntry('club/weather.wind')).toBeNull();
  });

  it('finds every entry by its type', () => {
    for (const entry of blockEntries()) expect(blockEntry(entry.type)).toBe(entry);
  });

  it('has blocks built in under types of their form, each once, in a group', () => {
    const types = blockEntries().map((entry) => entry.type);
    expect(new Set(types).size).toBe(types.length);
    for (const entry of blockEntries().filter((each) => each.kind === 'builtin')) {
      expect(isBuiltinBlockType(entry.type), entry.type).toBe(true);
      expect(entry.plugin, entry.type).toBeUndefined();
      expect(blockGroupIds, entry.type).toContain(entry.group);
    }
  });

  it('has the parts of the TV big screen as blocks of the race', () => {
    const tvParts = ['header', 'lane-cards', 'footer'];
    for (const type of tvParts) {
      const entry = blockEntry(type);
      expect(entry?.kind, type).toBe('builtin');
      expect(entry?.group, type).toBe('race');
      expect(entry?.commands, type).toBe('none');
      expect(entry?.names.title, type).toHaveProperty('key');
      expect(entry?.names.note, type).toHaveProperty('key');
    }
    // Only the cards show lanes.
    expect(tvParts.filter((type) => blockEntry(type)?.lanes)).toEqual(['lane-cards']);
  });

  it('has the parts of the timing tower as blocks of the race, the board with lanes', () => {
    const towerParts = ['tower-list', 'tower-side'];
    for (const type of towerParts) {
      const entry = blockEntry(type);
      expect(entry?.kind, type).toBe('builtin');
      expect(entry?.group, type).toBe('race');
      expect(entry?.commands, type).toBe('none');
      expect(entry?.settings, type).toEqual([]);
      expect(entry?.names.title, type).toHaveProperty('key');
      expect(entry?.names.note, type).toHaveProperty('key');
    }
    expect(towerParts.filter((type) => blockEntry(type)?.lanes)).toEqual(['tower-list']);
  });

  it('has the cards of the driver cockpit as a block of the race with lanes', () => {
    const entry = blockEntry('cockpit-cards');
    expect(entry).toMatchObject({
      kind: 'builtin',
      group: 'race',
      commands: 'none',
      settings: [],
      lanes: true,
    });
    expect(entry?.names.title).toHaveProperty('key');
    expect(entry?.names.note).toHaveProperty('key');
  });

  it('has the two parts of the cockpit in columns as blocks of the race, the columns with lanes', () => {
    const columnsParts = ['cockpit-columns', 'track-power'];
    for (const type of columnsParts) {
      const entry = blockEntry(type);
      expect(entry, type).toMatchObject({
        kind: 'builtin',
        group: 'race',
        commands: 'none',
        settings: [],
      });
      expect(entry?.names.title, type).toHaveProperty('key');
      expect(entry?.names.note, type).toHaveProperty('key');
    }
    expect(columnsParts.filter((type) => blockEntry(type)?.lanes)).toEqual(['cockpit-columns']);
  });

  it('has the two parts of the sports gauges as blocks of the race, the dials with lanes', () => {
    const sportParts = ['sport-header', 'sport-dials'];
    for (const type of sportParts) {
      const entry = blockEntry(type);
      expect(entry, type).toMatchObject({
        kind: 'builtin',
        group: 'race',
        commands: 'none',
        settings: [],
      });
      expect(entry?.names.title, type).toHaveProperty('key');
      expect(entry?.names.note, type).toHaveProperty('key');
    }
    expect(sportParts.filter((type) => blockEntry(type)?.lanes)).toEqual(['sport-dials']);
  });

  it('has the two parts of the chronograph as blocks of the race, the watches with lanes', () => {
    const chronoParts = ['chrono-header', 'chrono-watches'];
    for (const type of chronoParts) {
      const entry = blockEntry(type);
      expect(entry, type).toMatchObject({
        kind: 'builtin',
        group: 'race',
        commands: 'none',
        settings: [],
      });
      expect(entry?.names.title, type).toHaveProperty('key');
      expect(entry?.names.note, type).toHaveProperty('key');
    }
    expect(chronoParts.filter((type) => blockEntry(type)?.lanes)).toEqual(['chrono-watches']);
  });

  it('has the two parts of the vintage board as blocks of the race, the board with lanes', () => {
    const vintageParts = ['vintage-board', 'vintage-clock'];
    for (const type of vintageParts) {
      const entry = blockEntry(type);
      expect(entry, type).toMatchObject({
        kind: 'builtin',
        group: 'race',
        commands: 'none',
        settings: [],
      });
      expect(entry?.names.title, type).toHaveProperty('key');
      expect(entry?.names.note, type).toHaveProperty('key');
    }
    expect(vintageParts.filter((type) => blockEntry(type)?.lanes)).toEqual(['vintage-board']);
  });

  it('has the three parts of the lane boards as blocks of the race, the boards with lanes', () => {
    const boardsParts = ['boards-header', 'lane-boards', 'boards-footer'];
    for (const type of boardsParts) {
      const entry = blockEntry(type);
      expect(entry, type).toMatchObject({
        kind: 'builtin',
        group: 'race',
        commands: 'none',
        settings: [],
      });
      expect(entry?.names.title, type).toHaveProperty('key');
      expect(entry?.names.note, type).toHaveProperty('key');
    }
    expect(boardsParts.filter((type) => blockEntry(type)?.lanes)).toEqual(['lane-boards']);
  });

  it('has the blocks of the race, those with lanes following the display', () => {
    const race = ['clock', 'laps', 'standings', 'lane-cards', 'start-lights', 'status'];
    for (const type of race) {
      const entry = blockEntry(type);
      expect(entry?.kind, type).toBe('builtin');
      expect(entry?.group, type).toBe('race');
      expect(entry?.commands, type).toBe('none');
    }
    expect(race.filter((type) => blockEntry(type)?.lanes)).toEqual([
      'standings',
      'lane-cards',
      'start-lights',
    ]);
    expect(blockEntry('logo')?.group).toBe('design');
  });

  it('has the blocks of times and analysis, and the extras of the kinds of race', () => {
    const times = ['last-laps', 'best-laps', 'lap-chart', 'sectors', 'ghost', 'best-notice'];
    const extras = ['fuel', 'tires', 'heat-plan', 'bracket', 'evening', 'series'];
    for (const [group, types] of [
      ['times', times],
      ['extras', extras],
    ] as const) {
      for (const type of types) {
        const entry = blockEntry(type);
        expect(entry?.kind, type).toBe('builtin');
        expect(entry?.group, type).toBe(group);
        expect(entry?.commands, type).toBe('none');
      }
    }
    // Those that show lanes follow the lanes of the display.
    expect([...times, ...extras].filter((type) => blockEntry(type)?.lanes)).toEqual([
      'last-laps',
      'best-laps',
      'lap-chart',
      'sectors',
      'ghost',
      'fuel',
      'tires',
    ]);
  });

  it('has every block the starter layout names', () => {
    const named = new Set(
      presentVariants(starterLayout()).flatMap(({ variant }) =>
        variant.blocks.map((block) => block.block),
      ),
    );
    for (const type of named) expect(blockEntry(type), type).not.toBeNull();
  });

  it('labels the settings of the blocks built in in every language, their options too', () => {
    const everyLanguage = [...languages].sort();
    for (const entry of blockEntries().filter((each) => each.kind === 'builtin')) {
      for (const field of entry.settings) {
        const at = `${entry.type}.${field.key}`;
        expect(Object.keys(field.label as object).sort(), at).toEqual(everyLanguage);
        if (field.type === 'choice') {
          for (const option of field.options) {
            expect(Object.keys(option.label as object).sort(), at).toEqual(everyLanguage);
          }
        }
      }
    }
  });

  it('has switches only for the blocks of the race, of times and of the extras', () => {
    for (const entry of blockEntries().filter((each) => each.group !== 'design')) {
      for (const field of entry.settings) {
        expect(field.type, `${entry.type}.${field.key}`).toBe('switch');
      }
    }
  });

  it('has the blocks of design, none showing lanes', () => {
    const design = ['logo', 'text', 'image', 'time-of-day', 'signup-qr', 'ticker'];
    expect(
      blockEntries()
        .filter((entry) => entry.group === 'design')
        .map((each) => each.type),
    ).toEqual(design);
    for (const type of design) {
      const entry = blockEntry(type)!;
      expect(entry.kind, type).toBe('builtin');
      expect(entry.commands, type).toBe('none');
      expect(entry.lanes, type).toBe(false);
    }
  });

  it('has the blocks of commands: the chaos button, race control and the phone', () => {
    expect(
      blockEntries()
        .filter((entry) => entry.group === 'commands')
        .map((each) => [each.type, each.commands, each.lanes]),
    ).toEqual([
      ['chaos-button', 'chaos', false],
      ['race-control', 'race_control', false],
      ['phone', 'race_control', true],
    ]);
    for (const type of ['chaos-button', 'race-control', 'phone']) {
      expect(blockEntry(type)?.kind, type).toBe('builtin');
      expect(blockEntry(type)?.settings, type).toEqual([]);
    }
    // Every other block gives none.
    expect(
      blockEntries()
        .filter((entry) => entry.commands !== 'none')
        .map((entry) => entry.type),
    ).toEqual(['chaos-button', 'race-control', 'phone']);
  });

  it('gives the head and the foot a switch per part, all on as on the TV big screen', () => {
    for (const type of ['header', 'footer']) {
      const settings = blockEntry(type)!.settings;
      expect(settings.length, type).toBeGreaterThan(0);
      for (const field of settings) {
        expect(field, `${type}.${field.key}`).toMatchObject({ type: 'switch', default: true });
      }
    }
  });

  it('gives every block settings a layout can hold and a size that fits', () => {
    for (const entry of blockEntries()) {
      expect(settingsFit(entry.settings), entry.type).toBe(true);
      const { min, preferred } = entry.size;
      expect(min[0] >= 1 && min[1] >= 1, entry.type).toBe(true);
      expect(preferred[0] >= min[0] && preferred[1] >= min[1], entry.type).toBe(true);
    }
  });
});
