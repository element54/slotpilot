/// <reference types="node" />
import { readdirSync, readFileSync } from 'node:fs';
import { afterEach, describe, expect, it } from 'vitest';
import type { FormDescription } from '../form/described';
import de from '../i18n/de';
import en from '../i18n/en';
import { BUILTIN_PREFIX, isReservedId, isValidId, RESERVED_IDS } from '../appearance/validate';
import type { Snapshot } from '../protocol';
import { previewSize } from '../preview';
import { builtinLayout, layoutToCopy } from '../blockLayouts/builtin';
import { layoutProblems } from '../blockLayouts/validate';
import { starterLayout } from '../blockLayouts/format';
import { layoutCapabilities } from '../blockLayouts/render';
import type { LayoutDetail, ViewPlugin } from '../api';
import { blockEntries, blockEntry } from './blockEntries';
import { entriesRevision } from './entriesRevision.svelte';
import { alarmAudible, warnsOfLostConnection } from './connectionAlarm';
import { hasGhost } from './ghost';
import { foldedCommands, keyCommand, showsRaceCommands } from './raceCommands';
import { hasRainEffect } from './rain';
import { showsLanes, showsLogo } from './route';
import { hasSlideshow } from './slideshow';
import { stepDesign } from './switch';
import {
  defaultView,
  isViewId,
  layoutDraftEntry,
  registerPackageEntries,
  replayEntries,
  resolveViewId,
  rotationOf,
  settingsFit,
  viewEntries,
  viewEntry,
  viewGroupIds,
  viewGroups,
} from './directory';
import {
  LAYOUT_DRAFT_VIEW,
  builtinViewId,
  builtinViewNames,
  shortName,
  type BuiltinViewName,
} from './viewIds';

/** What each built-in view can do, as the views behaved before there was a
 * directory: its group in the chooser, its shape, and its capabilities. */
const table = {
  tv: row('big', 'wide', { rain: true, slideshow: true, logo: true }),
  tower: row('big', 'tall', { slideshow: true, logo: true }),
  cockpit: row('driver', 'wide', { ghost: true, rain: true, slideshow: true }),
  columns: row('driver', 'wide', { ghost: true, rain: true, slideshow: true }),
  phone: row('driver', 'phone', {
    ghost: true,
    logo: true,
    lostConnection: 'during_run',
    laneChoice: 'pick',
    controls: 'phone',
  }),
  sport: row('analog', 'wide', { rain: true, slideshow: true, logo: true }),
  chrono: row('analog', 'wide', { rain: true, slideshow: true, logo: true }),
  vintage: row('analog', 'wide', {
    rain: true,
    slideshow: true,
    logo: true,
    resultLook: 'vintage',
  }),
  boards: row('big', 'wide', { ghost: true, rain: true, slideshow: true, logo: true }),
  bracket: row('other', 'wide', {
    lanes: false,
    rotation: false,
    covered: false,
    logo: true,
    controls: 'footer',
  }),
  chaos: row('other', 'wide', {
    lanes: false,
    rotation: false,
    covered: false,
    lostConnection: 'always',
    controls: 'chaos',
    arming: true,
  }),
};

interface Row {
  group: 'big' | 'driver' | 'analog' | 'other';
  shape: 'wide' | 'tall' | 'phone';
  lanes: boolean;
  rotation: boolean;
  ghost: boolean;
  rain: boolean;
  slideshow: boolean;
  logo: boolean;
  resultLook: 'standard' | 'vintage';
  covered: boolean;
  lostConnection: 'none' | 'always' | 'during_run';
  laneChoice: 'link' | 'pick';
  controls: 'overlay' | 'phone' | 'footer' | 'chaos';
  arming: boolean;
  startLights: 'frame';
}

/** A row of the table: a view with lanes that has none of the extras,
 * changed by `extras`. */
function row(group: Row['group'], shape: Row['shape'], extras: Partial<Row>): Row {
  return {
    group,
    shape,
    lanes: true,
    rotation: true,
    ghost: false,
    rain: false,
    slideshow: false,
    logo: false,
    resultLook: 'standard',
    covered: true,
    lostConnection: 'none',
    laneChoice: 'link',
    controls: 'overlay',
    arming: false,
    startLights: 'frame',
    ...extras,
  };
}

const rows = Object.entries(table) as [keyof typeof table, Row][];
/** The ids of the views of the table, in its order. */
const ids = (names: readonly (keyof typeof table)[]) => names.map((name) => builtinViewId(name));

const race = (state: string, chaos_switches: unknown[] = []) =>
  ({
    kind: 'race',
    state,
    meeting: null,
    start_lights: null,
    chaos_switches,
    sensor_bounce: [],
    track: { lanes: [] },
  }) as unknown as Snapshot;

const sizes = {
  wide: { width: 1920, height: 1080 },
  tall: { width: 1080, height: 1920 },
  phone: { width: 390, height: 844 },
};

describe('the built-in views as they behave', () => {
  it('are those of the table, in the order of the arrow keys and the menu', () => {
    expect(viewEntries().map((entry) => entry.id)).toEqual(ids(rows.map(([name]) => name)));
  });

  it.each(rows)('%s answers every question by its capabilities', (short, view) => {
    const name = builtinViewId(short);
    expect(showsLanes(name)).toBe(view.lanes);
    expect(stepDesign(name, 1) !== name).toBe(view.rotation);
    expect(hasGhost(name)).toBe(view.ghost);
    expect(hasRainEffect(name)).toBe(view.rain);
    expect(hasSlideshow(name)).toBe(view.slideshow);
    expect(showsLogo(name, false)).toBe(view.logo);
    expect(showsLogo(name, true)).toBe(view.logo || view.covered);
    expect(warnsOfLostConnection(name)).toBe(view.lostConnection !== 'none');
    const running = { state: 'running', start_lights: null } as const;
    const setup = { state: 'setup', start_lights: null } as const;
    expect(alarmAudible(name, null)).toBe(view.lostConnection === 'always');
    expect(alarmAudible(name, setup)).toBe(view.lostConnection === 'always');
    expect(alarmAudible(name, running)).toBe(view.lostConnection !== 'none');
    const none = { asking: false, recovery: false };
    expect(keyCommand('Enter', name, race('setup'), [], 'admin', none)).toBe(
      view.controls === 'chaos' ? null : 'start',
    );
    expect(showsRaceCommands(name, race('paused'), 'admin')).toBe(true);
    expect(foldedCommands(name, race('paused'), 'admin') !== null).toBe(view.controls === 'phone');
    expect(showsRaceCommands(name, race('paused', [0]), 'admin')).toBe(view.controls !== 'chaos');
    expect(previewSize({ area: 'display', view: name, scene: null })).toEqual(sizes[view.shape]);
    const groups = viewGroups().filter((group) => group.entries.some((entry) => entry.id === name));
    expect(groups.map((group) => group.id)).toEqual([view.group]);
  });
});

describe('the directory', () => {
  it('has an entry per built-in view, in the order of their names', () => {
    expect(viewEntries().map((entry) => entry.id)).toEqual(builtinViewNames.map(builtinViewId));
    expect(builtinViewNames.map(builtinViewId)).toEqual(ids(rows.map(([name]) => name)));
  });

  it.each(rows)('gives %s the capabilities of the table', (name, view) => {
    const entry = viewEntry(builtinViewId(name))!;
    const { group, shape, ...capabilities } = view;
    expect(entry).toMatchObject({ kind: 'builtin', group, shape, ...capabilities });
    expect(entry.covered).toBe(entry.lanes);
  });

  it('names each view by keys of both languages', () => {
    for (const entry of viewEntries()) {
      const name = shortName(entry.id);
      expect(entry.names).toEqual({
        title: { key: `view.design.${name}` },
        tile: { key: `view.design_tile.${name}` },
        note: { key: `view.design_note.${name}` },
      });
      const keys = [
        ...Object.values(entry.names).map((label) => ('key' in label ? label.key : '')),
        ...(entry.hint ? [entry.hint] : []),
      ];
      for (const key of keys) {
        expect(de).toHaveProperty([key]);
        expect(en).toHaveProperty([key]);
      }
    }
  });

  it('gives the chooser a hint for the views without lanes only', () => {
    const hints = viewEntries().map((entry) => [entry.id, entry.hint]);
    expect(hints.filter(([, hint]) => hint !== null)).toEqual([
      ['slotpilot-bracket', 'view.bracket_hint'],
      ['slotpilot-chaos', 'view.chaos_hint'],
    ]);
  });

  it('gives every view an icon of its own', () => {
    const icons = viewEntries().map((entry) => entry.icon);
    expect(icons.every((icon) => typeof icon === 'function')).toBe(true);
    expect(new Set(icons).size).toBe(icons.length);
  });

  it('gives the built-in views no settings of their own', () => {
    for (const entry of viewEntries()) {
      expect(entry.settings).toEqual([]);
      expect(settingsFit(entry.settings)).toBe(true);
    }
  });

  it('has the layout of each view made of blocks, to be copied as a layout of its own', () => {
    for (const entry of viewEntries()) {
      const name = shortName(entry.id) as BuiltinViewName;
      expect(entry.layout, name).toBe(builtinLayout(name));
    }
    // The eight views of a grid are made of blocks; the phone, the chaos
    // button and the bracket stay components of their own.
    const grids = [
      'tv',
      'tower',
      'cockpit',
      'columns',
      'sport',
      'chrono',
      'vintage',
      'boards',
    ] as const;
    for (const name of grids) {
      const entry = viewEntry(builtinViewId(name))!;
      expect(entry.layout, name).not.toBeNull();
      expect(layoutProblems(layoutToCopy(entry.layout!)), name).toEqual([]);
    }
    for (const name of ['phone', 'chaos', 'bracket'] as const) {
      expect(viewEntry(builtinViewId(name))!.layout, name).toBeNull();
    }
  });

  it('takes own settings of text, numbers, choices, colours and switches under plain keys', () => {
    const field = (type: string, key = 'size') => ({ type, key, label: 'Size' });
    const fits = (...fields: unknown[]) => settingsFit(fields as unknown as FormDescription);
    for (const type of ['text', 'number', 'choice', 'color', 'switch'])
      expect(fits(field(type))).toBe(true);
    for (const type of ['font', 'image', 'secret']) expect(fits(field(type))).toBe(false);
    expect(fits({ type: 'group', key: 'look', label: 'Look', fields: [field('color')] })).toBe(
      true,
    );
    expect(fits({ type: 'group', key: 'look', label: 'Look', fields: [field('image')] })).toBe(
      false,
    );
    for (const key of ['Size', '1st', 'the-size', 'x'.repeat(33), '']) {
      expect(fits(field('text', key))).toBe(false);
    }
    expect(fits(field('text', 'x'.repeat(32)), field('number', 'big_2'))).toBe(true);
    expect(fits(field('text'), field('number'))).toBe(false);
  });

  it('keeps every id from packages, as one of the things built into the program', () => {
    for (const entry of viewEntries()) {
      expect(entry.id.startsWith(BUILTIN_PREFIX)).toBe(true);
      expect(isValidId(entry.id)).toBe(true);
      expect(isReservedId(entry.id)).toBe(true);
    }
  });

  it('names no view like a theme built into the program', () => {
    const themes = readdirSync(new URL('../../../../builtin/extensions/', import.meta.url), {
      withFileTypes: true,
    })
      .filter((entry) => entry.isDirectory())
      .map((entry) => entry.name);
    expect(themes.length).toBeGreaterThan(0);
    for (const theme of themes) expect(isViewId(theme)).toBe(false);
  });

  it('understands the older name of each view for good: links and presets hold them', () => {
    // Printed QR codes, bookmarks and saved presets still name the views
    // by their names of before their ids had `slotpilot-`; never drop one.
    const first = 'tv tower cockpit columns phone sport chrono vintage bracket chaos'.split(' ');
    expect(viewEntries().flatMap((entry) => entry.aliases)).toEqual(first);
    // A view built in later never had such a name and gets none.
    for (const entry of viewEntries()) {
      const name = shortName(entry.id);
      expect(entry.aliases).toEqual(first.includes(name) ? [name] : []);
    }
  });

  it('keeps every older name from packages and apart from the ids', () => {
    const ids = viewEntries().map((entry) => entry.id);
    const aliases = viewEntries().flatMap((entry) => entry.aliases);
    expect(new Set(aliases).size).toBe(aliases.length);
    for (const alias of aliases) {
      expect(RESERVED_IDS).toContain(alias);
      expect(ids).not.toContain(alias);
    }
  });

  it('looks views up by their ids, older names only where asked', () => {
    for (const entry of viewEntries()) {
      expect(viewEntry(entry.id)).toBe(entry);
      expect(isViewId(entry.id)).toBe(true);
      expect(resolveViewId(entry.id)).toBe(entry.id);
      for (const alias of entry.aliases) {
        expect(viewEntry(alias)).toBeNull();
        expect(resolveViewId(alias)).toBe(entry.id);
      }
    }
    for (const unknown of ['', 'TV', 'slotpilot-neon', 'standard', '%74v']) {
      expect(viewEntry(unknown)).toBeNull();
      expect(isViewId(unknown)).toBe(false);
      expect(resolveViewId(unknown)).toBeNull();
    }
    expect(isViewId(null)).toBe(false);
    expect(resolveViewId(null)).toBeNull();
  });

  it('steps through the views with lanes, replays in them and starts with the TV', () => {
    const withLanes = rows.filter(([, view]) => view.lanes).map(([name]) => name);
    expect(rotationOf()).toEqual(ids(withLanes));
    expect(replayEntries().map((entry) => entry.id)).toEqual(ids(withLanes));
    expect(defaultView().id).toBe('slotpilot-tv');
  });

  it('offers the views in the groups and tiles of the chooser', () => {
    expect(viewGroupIds).toEqual(['big', 'driver', 'analog', 'other', 'own', 'plugin']);
    // Without layouts of packages, no group of one's own.
    expect(viewGroups().map((group) => group.id)).toEqual(['big', 'driver', 'analog', 'other']);
    expect(viewGroups().map((group) => [group.id, group.entries.map((entry) => entry.id)])).toEqual(
      [
        ['big', ids(['tv', 'tower', 'boards'])],
        ['driver', ids(['cockpit', 'columns', 'phone'])],
        ['analog', ids(['sport', 'chrono', 'vintage'])],
        ['other', ids(['chaos', 'bracket'])],
      ],
    );
    const grouped = viewGroups().flatMap((group) => group.entries.map((entry) => entry.id));
    expect([...grouped].sort()).toEqual(
      viewEntries()
        .map((entry) => entry.id)
        .sort(),
    );
  });
});

/** A layout of a package as `GET /api/views` gives it. */
const layoutDetail = (id: string, name = 'Club TV', layout: unknown = starterLayout()) =>
  ({ id, name, version: '1.0.0', enabled: true, own: true, layout, files: {} }) as LayoutDetail;

describe('the entries of packages', () => {
  afterEach(() => registerPackageEntries({ layouts: [] }));

  it('puts each layout after the views built in, by the name of its package', () => {
    const builtin = viewEntries();
    registerPackageEntries({
      layouts: [layoutDetail('club/tv'), layoutDetail('9/board', 'Board')],
    });
    expect(viewEntries().slice(0, builtin.length)).toEqual(builtin);
    expect(viewEntries().map((entry) => entry.id)).toEqual([
      ...builtin.map((entry) => entry.id),
      'club/tv',
      '9/board',
    ]);
    const entry = viewEntry('club/tv')!;
    expect(entry).toMatchObject({
      id: 'club/tv',
      aliases: [],
      kind: 'layout',
      names: {
        title: { text: 'Club TV' },
        tile: { text: 'Club TV' },
        note: { key: 'view_packages.layout_note' },
      },
      group: 'own',
      settings: [],
      layout: null,
      ...layoutCapabilities(starterLayout()),
    });
    expect(entry.layoutPackage).toEqual(layoutDetail('club/tv'));
    expect(de).toHaveProperty(['view_packages.layout_note']);
    expect(en).toHaveProperty(['view_packages.layout_note']);
  });

  it('finds them as it finds those built in, and steps and replays in them', () => {
    registerPackageEntries({ layouts: [layoutDetail('club/tv')] });
    expect(isViewId('club/tv')).toBe(true);
    expect(resolveViewId('club/tv')).toBe('club/tv');
    expect(rotationOf().at(-1)).toBe('club/tv');
    expect(stepDesign('club/tv', 1)).toBe(rotationOf()[0]);
    expect(replayEntries().at(-1)?.id).toBe('club/tv');
    expect(showsLanes('club/tv')).toBe(true);
    expect(hasRainEffect('club/tv')).toBe(true);
    expect(previewSize({ area: 'display', view: 'club/tv', scene: null })).toEqual(sizes.wide);
    expect(defaultView().id).toBe('slotpilot-tv');
  });

  it('offers them as tiles in a group of their own, after the others', () => {
    const before = viewGroups();
    registerPackageEntries({
      layouts: [layoutDetail('club/tv'), layoutDetail('9/board', 'Board')],
    });
    const groups = viewGroups();
    expect(groups.slice(0, before.length)).toEqual(before);
    expect(groups.map((group) => group.id)).toEqual(viewGroupIds.filter((id) => id !== 'plugin'));
    expect(groups.at(-1)!.entries.map((entry) => entry.id)).toEqual(['club/tv', '9/board']);
    expect(groups.at(-1)!.entries.every((entry) => entry.group === 'own')).toBe(true);
    registerPackageEntries({ layouts: [] });
    expect(viewGroups()).toEqual(before);
  });

  it('gives the draft of the layout editor an entry of its own, in no list', () => {
    const draft = layoutDetail('draft', 'My draft');
    const entry = layoutDraftEntry(draft)!;
    expect(entry).toMatchObject({
      id: LAYOUT_DRAFT_VIEW,
      kind: 'layout',
      names: { title: { text: 'My draft' } },
      ...layoutCapabilities(starterLayout()),
    });
    expect(entry.layoutPackage).toEqual(draft);
    expect(viewEntry(LAYOUT_DRAFT_VIEW)).toBeNull();
    expect(isReservedId(LAYOUT_DRAFT_VIEW)).toBe(true);
    expect(layoutDraftEntry(layoutDetail('draft', 'Broken', { variants: {} }))).toBeNull();
  });

  it('names every group of the chooser in both languages', () => {
    for (const group of viewGroupIds) {
      expect(de).toHaveProperty([`view.design_group.${group}`]);
      expect(en).toHaveProperty([`view.design_group.${group}`]);
    }
  });

  it('replaces those put there before, and forgets one no longer given', () => {
    registerPackageEntries({ layouts: [layoutDetail('club/tv'), layoutDetail('club/board')] });
    const old = viewEntry('club/tv');
    registerPackageEntries({ layouts: [layoutDetail('club/tv', 'Club TV 2')] });
    expect(viewEntry('club/board')).toBeNull();
    expect(viewEntry('club/tv')).not.toBe(old);
    expect(viewEntry('club/tv')!.names.title).toEqual({ text: 'Club TV 2' });
    registerPackageEntries({ layouts: [] });
    expect(viewEntry('club/tv')).toBeNull();
    expect(resolveViewId('club/tv')).toBeNull();
  });

  it('leaves out reserved ids, ids given twice and layouts it cannot read', () => {
    const count = viewEntries().length;
    registerPackageEntries({
      layouts: [
        layoutDetail('slotpilot-tv', 'Fake'),
        layoutDetail('tv', 'Fake'),
        // A package's id SlotPilot keeps for itself.
        layoutDetail('slotpilot-x/tv', 'Fake'),
        layoutDetail('club/tv'),
        layoutDetail('club/tv', 'Again'),
        layoutDetail('broken', 'Broken', { variants: {} }),
      ],
    });
    expect(viewEntries().length).toBe(count + 1);
    expect(viewEntry('slotpilot-tv')!.kind).toBe('builtin');
    expect(resolveViewId('tv')).toBe('slotpilot-tv');
    expect(viewEntry('club/tv')!.names.title).toEqual({ text: 'Club TV' });
    expect(viewEntry('broken')).toBeNull();
    expect(viewEntry('slotpilot-x/tv')).toBeNull();
  });

  it('counts its revision up with each change, for the UI to follow', () => {
    const before = entriesRevision.current;
    registerPackageEntries({ layouts: [layoutDetail('club/tv')] });
    expect(entriesRevision.current).toBe(before + 1);
  });
});

/** A plugin as `GET /api/views` gives it, with a view and a block. */
const viewPlugin = (id = 'lap-board/board', more: Partial<ViewPlugin> = {}): ViewPlugin => ({
  id,
  name: 'Lap board',
  version: '1.2.0',
  api: 1,
  features: [],
  checksum: 'abc',
  base: `/api/extensions/${id.split('/')[0]}/v/abc/`,
  settings: { club: 'Slot club', motto: null },
  views: [
    {
      id,
      title: { en: 'Lap board', de: 'Rundentafel' },
      module: 'web/board.js',
      shape: 'wide',
      lanes: true,
      settings: [{ type: 'text', key: 'title', label: 'Title' }],
    },
    {
      id: `${id}.split`,
      name: 'split',
      title: 'Split board',
      note: 'Two halves',
      module: 'web/split.js',
      shape: 'tall',
      lanes: false,
      settings: [],
    },
  ],
  blocks: [
    {
      type: `${id}.laps`,
      name: 'laps',
      title: 'Last laps',
      module: 'web/laps.js',
      size: { min: [2, 1], preferred: [4, 3] },
      lanes: true,
      settings: [{ type: 'switch', key: 'best', label: 'Best' }],
    },
  ],
  ...more,
});

describe('the views and blocks of plugins', () => {
  afterEach(() => registerPackageEntries({ layouts: [] }));

  it('puts the views of plugins after the layouts, in a group of their own', () => {
    const builtin = viewEntries().map((entry) => entry.id);
    registerPackageEntries({ layouts: [layoutDetail('club/tv')], plugins: [viewPlugin()] });
    expect(viewEntries().map((entry) => entry.id)).toEqual([
      ...builtin,
      'club/tv',
      'lap-board/board',
      'lap-board/board.split',
    ]);
    expect(viewGroups().map((group) => group.id)).toEqual([...viewGroupIds]);
    expect(
      viewGroups()
        .at(-1)!
        .entries.map((entry) => entry.id),
    ).toEqual(['lap-board/board', 'lap-board/board.split']);
    const plugin = { id: 'lap-board/board', version: '1.2.0', settings: { club: 'Slot club' } };
    expect(viewEntry('lap-board/board')).toMatchObject({
      kind: 'plugin',
      aliases: [],
      names: {
        title: { text: { en: 'Lap board', de: 'Rundentafel' } },
        tile: { text: { en: 'Lap board', de: 'Rundentafel' } },
        note: { key: 'view_packages.plugin_note' },
      },
      group: 'plugin',
      shape: 'wide',
      lanes: true,
      rotation: true,
      rain: true,
      slideshow: true,
      covered: true,
      controls: 'overlay',
      laneChoice: 'link',
      settings: [{ type: 'text', key: 'title', label: 'Title' }],
      layout: null,
      layoutPackage: null,
      pluginView: { plugin, base: '/api/extensions/lap-board/v/abc/', module: 'web/board.js' },
    });
    expect(viewEntry('lap-board/board.split')).toMatchObject({
      names: { note: { text: 'Two halves' } },
      shape: 'tall',
      lanes: false,
      rain: false,
    });
    expect(isViewId('lap-board/board.split')).toBe(true);
    expect(rotationOf().at(-1)).toBe('lap-board/board.split');
    expect(replayEntries().at(-1)?.id).toBe('lap-board/board');
    expect(de).toHaveProperty(['view_packages.plugin_note']);
    expect(en).toHaveProperty(['view_packages.plugin_note']);
    expect(de).toHaveProperty(['view.design_group.plugin']);
    expect(en).toHaveProperty(['view.design_group.plugin']);
  });

  it('puts the blocks of plugins into the directory of the blocks, without commands', () => {
    const builtin = blockEntries();
    registerPackageEntries({ layouts: [], plugins: [viewPlugin()] });
    expect(blockEntries().slice(0, builtin.length)).toEqual(builtin);
    expect(blockEntry('lap-board/board.laps')).toMatchObject({
      type: 'lap-board/board.laps',
      kind: 'plugin',
      names: { title: { text: 'Last laps' }, note: { text: '' } },
      group: 'plugin',
      settings: [{ type: 'switch', key: 'best', label: 'Best' }],
      size: { min: [2, 1], preferred: [4, 3] },
      lanes: true,
      commands: 'none',
      plugin: 'lap-board/board',
      source: {
        plugin: { id: 'lap-board/board', version: '1.2.0', settings: { club: 'Slot club' } },
        base: '/api/extensions/lap-board/v/abc/',
        module: 'web/laps.js',
      },
    });
    registerPackageEntries({ layouts: [] });
    expect(blockEntry('lap-board/board.laps')).toBeNull();
    expect(blockEntries()).toEqual(builtin);
  });

  it('leaves out a plugin of another version or needing an addition this one lacks', () => {
    registerPackageEntries({
      layouts: [],
      plugins: [
        viewPlugin('old/board', { api: 2 }),
        viewPlugin('new/board', { features: ['publish'] }),
      ],
    });
    expect(viewEntry('old/board')).toBeNull();
    expect(viewEntry('new/board')).toBeNull();
    expect(blockEntry('old/board.laps')).toBeNull();
    expect(blockEntry('new/board.laps')).toBeNull();
  });

  it('leaves out a view or block whose settings break the rules, or a block of another plugin', () => {
    const plugin = viewPlugin();
    registerPackageEntries({
      layouts: [],
      plugins: [
        {
          ...plugin,
          views: [{ ...plugin.views[0], settings: [{ type: 'secret', key: 'x', label: 'X' }] }],
          blocks: [
            { ...plugin.blocks[0], settings: [{ type: 'font', key: 'x', label: 'X' }] },
            { ...plugin.blocks[0], type: 'other/board.laps' },
          ],
        },
      ],
    });
    expect(viewEntry('lap-board/board')).toBeNull();
    expect(blockEntry('lap-board/board.laps')).toBeNull();
    expect(blockEntry('other/board.laps')).toBeNull();
  });
});

describe('viewIds', () => {
  it('gives each built-in view an id of its name with slotpilot- before it', () => {
    expect(builtinViewId('tv')).toBe('slotpilot-tv');
    for (const name of builtinViewNames) expect(builtinViewId(name)).toBe(`slotpilot-${name}`);
  });

  it('gives the short name of a built-in id', () => {
    for (const name of builtinViewNames) expect(shortName(builtinViewId(name))).toBe(name);
    expect(shortName('slotpilot-tv')).toBe('tv');
    expect(shortName('club-board')).toBe('club-board');
  });
});

/** The names and ids of the views built in, as a pattern. */
const builtinNames = [...new Set(builtinViewNames.flatMap((name) => [name, builtinViewId(name)]))]
  .sort((a, b) => b.length - a.length)
  .join('|');
/** A comparison of a view's id (`design`, `view`, `id`, as a property too,
 * as `settings.design` or `entry.id`) with a built-in name or id, either way
 * round, and a fixed address of a view. Other comparisons with such a word,
 * as of a result screen (`result === 'bracket'`) or an event
 * (`kind === 'chaos'`), are not one. */
const byName = new RegExp(
  [
    `\\b(?:design|view|id)\\s*[!=]==?\\s*['"\`](?:${builtinNames})['"\`]`,
    `['"\`](?:${builtinNames})['"\`]\\s*[!=]==?\\s*(?:[\\w$]+\\.)*(?:design|view|id)\\b`,
    `/view/(?:${builtinNames})\\b`,
  ].join('|'),
  'g',
);
/** Where `source` compares a view with a built-in name, outside the lines
 * of comments, which may show an address as an example. */
const comparedByName = (source: string) =>
  source
    .split('\n')
    .filter((line) => !/^\s*(?:\/\/|\/?\*|<!--)/.test(line))
    .flatMap((line) => line.match(byName) ?? []);

/** The folder of the UI's sources, `ui/src/`. */
const sourceDir = new URL('../../', import.meta.url);
/** The sources that may name the built-in views, each with its reason. */
const namingViews: Record<string, string> = {
  'lib/views/viewIds.ts': 'gives the built-in views their names and ids',
  'lib/views/directory.ts': 'gives each built-in view its entry',
  'views/builtinViews.ts': 'mounts each built-in view through its adapter',
  'views/DesignPreview.svelte': 'draws the sketch of each built-in view',
};
/** The UI's sources, as paths from `ui/src/`, but its tests. */
const sources = (readdirSync(sourceDir, { recursive: true }) as string[])
  .map((path) => path.split('\\').join('/'))
  .filter((path) => /\.(?:ts|svelte)$/.test(path) && !/\.test\.ts$/.test(path))
  .sort();

describe('the views of the UI', () => {
  it('finds a view compared with a built-in name, and nothing else', () => {
    expect(comparedByName("const chaos = $derived(settings.design === 'chaos');")).toEqual([
      "design === 'chaos'",
    ]);
    expect(comparedByName("if ('phone' !== entry.view) return;")).toEqual([
      "'phone' !== entry.view",
    ]);
    expect(comparedByName('vintage={target.id === "vintage"}')).toEqual(['id === "vintage"']);
    expect(comparedByName("entry.id === 'slotpilot-tv'")).toEqual(["id === 'slotpilot-tv'"]);
    expect(comparedByName('href="/view/phone"')).toEqual(['/view/phone']);
    expect(comparedByName('href="/view/slotpilot-phone?lanes=1"')).toEqual([
      '/view/slotpilot-phone',
    ]);
    expect(comparedByName('// e.g. `/view/tv`\n/** or `/view/tv/` */\n * `/view/phone`')).toEqual(
      [],
    );
    expect(
      comparedByName(
        "result === 'bracket' || event.kind === 'chaos' || race.meeting === 'bracket' || " +
          "trackTab === 'chaos' || meeting.format === 'bracket' || result.ranking === 'bracket' || " +
          'design === other || `/view/${id}`',
      ),
    ).toEqual([]);
  });

  it('reads all sources of the UI, those that name the views among them', () => {
    expect(sources.length).toBeGreaterThan(100);
    for (const path of [...Object.keys(namingViews), 'views/ViewPage.svelte', 'lib/views/host.ts'])
      expect(sources).toContain(path);
  });

  it('reach their views only through the directory, never by a built-in name', () => {
    for (const path of sources) {
      if (path in namingViews) continue;
      const source = readFileSync(new URL(path, sourceDir), 'utf8');
      expect(comparedByName(source), path).toEqual([]);
    }
  });
});
