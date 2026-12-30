import { afterEach, describe, expect, it } from 'vitest';
import type { LayoutDetail, Preset } from './api';
import { starterLayout } from './blockLayouts/format';
import {
  entriesOf,
  entryUrl,
  extensionTabs,
  foldOpen,
  initialMenuOpen,
  isWidePage,
  lastEntry,
  menuFor,
  pageAllowed,
  pageUrl,
  pages,
  parseFolds,
  placeFromPath,
  sameEditor,
  storeFold,
  type Entry,
} from './menu';
import { menuPresets } from './menuPresets.svelte';
import { registerPackageEntries } from './views/directory';

const nameOf = (entry: Entry) => ('page' in entry ? entry.page : `preset:${entry.preset.slug}`);

/** The sections and their pages, as plain names; a group as
 * `[group, [pages]]`. */
function outline(role: Parameters<typeof menuFor>[0]) {
  return menuFor(role).map((section) => [
    section.section,
    section.items.map((item) =>
      'group' in item ? [item.group, item.entries.map(nameOf)] : nameOf(item),
    ),
  ]);
}

/** The public section as everyone sees it. */
const publicSection = [
  'public',
  [
    'race',
    'view_chooser',
    ['evaluation', ['results', 'records', 'statistics', 'log']],
    ['competitions', ['race_days']],
  ],
];

/** The race control section, flat, as race control and administrators see it. */
const raceControlSection = [
  'race_control',
  ['drivers', 'teams', 'cars', 'signups', 'race_profiles', 'slideshow', 'lap_log', 'command_log'],
];

describe('menuFor', () => {
  it('shows spectators only the public pages, grouped by task', () => {
    expect(outline(null)).toEqual([publicSection]);
  });

  it('adds the race control section for race control, without groups', () => {
    // The OSRP devices page is for administrators only: race control sees
    // no admin section.
    expect(outline('race_control')).toEqual([publicSection, raceControlSection]);
  });

  it('shows administrators all sections, in order, the admin pages only in groups', () => {
    expect(outline('admin')).toEqual([
      publicSection,
      raceControlSection,
      [
        'admin',
        [
          ['track_devices', ['track_profiles', 'osrp_devices', 'track_test', 'connector_test']],
          ['access', ['users', 'login_settings', 'api_tokens']],
          ['output', ['extensions', 'result_settings', 'speech_settings']],
          ['system', ['network_settings', 'browser_settings', 'backup', 'data_import', 'service']],
        ],
      ],
    ]);
  });

  it('puts the loose entries of every section before its groups', () => {
    menuPresets.put([
      { slug: 'tv', name: 'TV', settings: { design: 'slotpilot-tv' }, in_menu: true },
    ]);
    try {
      for (const role of [null, 'race_control', 'admin'] as const) {
        for (const { items } of menuFor(role)) {
          const firstGroup = items.findIndex((item) => 'group' in item);
          if (firstGroup < 0) continue;
          expect(items.slice(firstGroup).every((item) => 'group' in item)).toBe(true);
        }
      }
    } finally {
      menuPresets.put([]);
    }
  });

  it('lists every page of the app once, but the analysis and those outside the sections', () => {
    const names = menuFor('admin').flatMap((section) => entriesOf(section.items).map(nameOf));
    const outside = ['analysis', 'about', 'account', 'login'];
    expect([...names].sort()).toEqual(pages.filter((page) => !outside.includes(page)).sort());
  });
});

describe('the displays in the menu', () => {
  afterEach(() => {
    menuPresets.put([]);
    registerPackageEntries({ layouts: [] });
  });

  const preset = (slug: string, name: string, inMenu: boolean): Preset => ({
    slug,
    name,
    settings: { design: 'slotpilot-tv' },
    in_menu: inMenu,
  });
  const displays = (role: Parameters<typeof menuFor>[0] = null) =>
    menuFor(role)
      .filter((section) => section.section === 'views')
      .flatMap((section) => entriesOf(section.items).map(nameOf));

  it('are the presets marked for it, by name, for everyone', () => {
    menuPresets.put([
      preset('tv', 'TV', true),
      preset('hall', 'hall', true),
      preset('phone', 'Phone', false),
      preset('big', 'Big screen', true),
    ]);
    const expected = ['preset:big', 'preset:hall', 'preset:tv'];
    expect(displays()).toEqual(expected);
    expect(displays('admin')).toEqual(expected);
    expect(outline(null).map(([section]) => section)).toEqual(['public', 'views']);
  });

  it('are hidden without a preset marked for the menu', () => {
    menuPresets.put([preset('tv', 'TV', false)]);
    expect(menuFor('admin').map((section) => section.section)).not.toContain('views');
  });

  it('follow the presets as they change', () => {
    menuPresets.put([preset('tv', 'TV', true)]);
    expect(displays()).toEqual(['preset:tv']);
    menuPresets.put([preset('tv', 'TV', false), preset('hall', 'Hall', true)]);
    expect(displays()).toEqual(['preset:hall']);
  });

  it('do not list the views built in or those of packages', () => {
    registerPackageEntries({ layouts: [layout('club-tv')] });
    const names = menuFor('admin').flatMap((section) => entriesOf(section.items).map(nameOf));
    expect(names.filter((name) => name.startsWith('view:'))).toEqual([]);
    expect(names).not.toContain('preset:club-tv');
  });

  it('link to the preset as the view chooser opens it', () => {
    menuPresets.put([preset('tv wohnzimmer', 'TV', true)]);
    const [entry] = entriesOf(menuFor(null).find((s) => s.section === 'views')!.items);
    expect(entryUrl(entry)).toBe('/preset/tv%20wohnzimmer');
    expect(entryUrl({ page: 'results' })).toBe('/results');
  });
});

const layout = (id: string) =>
  ({
    id,
    name: id,
    version: '1.0.0',
    enabled: true,
    layout: starterLayout(),
    files: {},
  }) as LayoutDetail;

describe('menu entries', () => {
  it('does not list the analysis: it opens from the results', () => {
    const names = menuFor('admin').flatMap((section) => entriesOf(section.items).map(nameOf));
    expect(names).not.toContain('analysis');
    expect(names).not.toContain('view:analysis');
  });

  it('opens the analysis as a page for everyone, with a path of its own', () => {
    expect(pageAllowed('analysis', null)).toBe(true);
    expect(pageUrl('analysis')).toBe('/analysis');
    expect(placeFromPath('/analysis').page).toBe('analysis');
    expect(isWidePage('analysis')).toBe(true);
    expect(isWidePage('records')).toBe(true);
  });
});

describe('the about page', () => {
  it('is the last entry, for everyone, outside the sections', () => {
    expect(lastEntry).toEqual({ page: 'about' });
    expect(pageAllowed('about', null)).toBe(true);
    expect(pageAllowed('about', 'race_control')).toBe(true);
    expect(pageAllowed('about', 'admin')).toBe(true);
    const names = menuFor('admin').flatMap((section) => entriesOf(section.items).map(nameOf));
    expect(names).not.toContain('about');
  });

  it('has a path of its own', () => {
    expect(pageUrl('about')).toBe('/about');
    expect(placeFromPath('/about').page).toBe('about');
    expect(isWidePage('about')).toBe(false);
  });
});

describe('pageAllowed', () => {
  it('allows the public pages to everyone', () => {
    expect(pageAllowed('race', null)).toBe(true);
    expect(pageAllowed('results', null)).toBe(true);
    expect(pageAllowed('records', null)).toBe(true);
    expect(pageAllowed('log', null)).toBe(true);
  });

  it('allows the login page only without a login', () => {
    expect(pageAllowed('login', null)).toBe(true);
    expect(pageAllowed('login', 'admin')).toBe(false);
  });

  it('allows the account page to anyone logged in', () => {
    expect(pageAllowed('account', null)).toBe(false);
    expect(pageAllowed('account', 'race_control')).toBe(true);
    // Race control open to everyone: its pages, but still the login.
    expect(pageAllowed('login', 'race_control', false)).toBe(true);
    expect(pageAllowed('account', 'race_control', false)).toBe(false);
    expect(pageAllowed('drivers', 'race_control', false)).toBe(true);
    expect(pageAllowed('users', 'race_control', false)).toBe(false);
  });

  it('follows the roles for the other pages', () => {
    expect(pageAllowed('drivers', null)).toBe(false);
    expect(pageAllowed('drivers', 'race_control')).toBe(true);
    expect(pageAllowed('cars', null)).toBe(false);
    expect(pageAllowed('cars', 'race_control')).toBe(true);
    expect(pageAllowed('race_profiles', 'race_control')).toBe(true);
    expect(pageAllowed('track_profiles', 'race_control')).toBe(false);
    expect(pageAllowed('users', 'race_control')).toBe(false);
    expect(pageAllowed('track_profiles', 'admin')).toBe(true);
    expect(pageAllowed('users', 'admin')).toBe(true);
    expect(pageAllowed('lap_log', null)).toBe(false);
    expect(pageAllowed('lap_log', 'race_control')).toBe(true);
    expect(pageAllowed('command_log', null)).toBe(false);
    expect(pageAllowed('command_log', 'race_control')).toBe(true);
    expect(pageAllowed('slideshow', null)).toBe(false);
    expect(pageAllowed('slideshow', 'race_control')).toBe(true);
    expect(pageAllowed('api_tokens', 'race_control')).toBe(false);
    expect(pageAllowed('api_tokens', 'admin')).toBe(true);
    expect(pageAllowed('extensions', 'race_control')).toBe(false);
    expect(pageAllowed('extensions', null)).toBe(false);
    expect(pageAllowed('extensions', 'admin')).toBe(true);
    expect(pageAllowed('track_test', 'race_control')).toBe(false);
    expect(pageAllowed('track_test', 'admin')).toBe(true);
    expect(pageAllowed('connector_test', 'race_control')).toBe(false);
    expect(pageAllowed('connector_test', 'admin')).toBe(true);
    expect(pageAllowed('backup', 'race_control')).toBe(false);
    expect(pageAllowed('backup', 'admin')).toBe(true);
    expect(pageAllowed('service', null)).toBe(false);
    expect(pageAllowed('service', 'race_control')).toBe(false);
    expect(pageAllowed('service', 'admin')).toBe(true);
    expect(pageUrl('service')).toBe('/service');
    expect(placeFromPath('/service').page).toBe('service');
    expect(pageAllowed('osrp_devices', null)).toBe(false);
    expect(pageAllowed('osrp_devices', 'race_control')).toBe(false);
    expect(pageAllowed('osrp_devices', 'admin')).toBe(true);
    expect(pageUrl('osrp_devices')).toBe('/osrp-devices');
    expect(placeFromPath('/osrp-devices').page).toBe('osrp_devices');
    expect(isWidePage('osrp_devices')).toBe(true);
    // A device is opened by its link, which may hold slashes and colons.
    const manage = { kind: 'manage', id: 'serial:/dev/ttyACM0' } as const;
    expect(pageUrl('osrp_devices', manage)).toBe('/osrp-devices/serial%3A%2Fdev%2FttyACM0/manage');
    expect(placeFromPath('/osrp-devices/serial%3A%2Fdev%2FttyACM0/manage')).toEqual({
      page: 'osrp_devices',
      editor: manage,
    });
    expect(placeFromPath('/osrp-devices/tcp%3Aosc.local%3A9000/manage').editor).toEqual({
      kind: 'manage',
      id: 'tcp:osc.local:9000',
    });
    // No form for a new device: one is entered by hand on the list.
    expect(placeFromPath('/osrp-devices/new').editor).toBeNull();
    for (const page of [
      'login_settings',
      'browser_settings',
      'network_settings',
      'speech_settings',
      'result_settings',
    ] as const) {
      expect(pageAllowed(page, null)).toBe(false);
      expect(pageAllowed(page, 'race_control')).toBe(false);
      expect(pageAllowed(page, 'admin')).toBe(true);
    }
  });
});

describe('initialMenuOpen', () => {
  it('keeps the choice of this browser', () => {
    expect(initialMenuOpen('closed', true)).toBe(false);
    expect(initialMenuOpen('open', false)).toBe(true);
  });

  it('is open where there is room for it and closed elsewhere by default', () => {
    expect(initialMenuOpen(null, true)).toBe(true);
    expect(initialMenuOpen(null, false)).toBe(false);
    expect(initialMenuOpen('nonsense', true)).toBe(true);
  });
});

describe('entriesOf', () => {
  it('lists the entries of groups in their place', () => {
    const public_ = menuFor(null).find((section) => section.section === 'public')!;
    expect(entriesOf(public_.items).map(nameOf)).toEqual([
      'race',
      'view_chooser',
      'results',
      'records',
      'statistics',
      'log',
      'race_days',
    ]);
  });
});

describe('foldOpen', () => {
  it('folds the views, admin and the groups of admin by default', () => {
    expect(foldOpen('public', {}, false)).toBe(true);
    expect(foldOpen('race_control', {}, false)).toBe(true);
    expect(foldOpen('views', {}, false)).toBe(false);
    expect(foldOpen('admin', {}, false)).toBe(false);
    expect(foldOpen('evaluation', {}, false)).toBe(true);
    expect(foldOpen('competitions', {}, false)).toBe(true);
    for (const group of ['track_devices', 'access', 'output', 'system'] as const) {
      expect(foldOpen(group, {}, false)).toBe(false);
    }
  });

  it('keeps what this browser opened or closed', () => {
    const folds = parseFolds(storeFold(parseFolds(storeFold({}, 'admin', true)), 'public', false));
    expect(foldOpen('admin', folds, false)).toBe(true);
    expect(foldOpen('public', folds, false)).toBe(false);
    expect(foldOpen('system', folds, false)).toBe(false);
    const groups = parseFolds(
      storeFold(parseFolds(storeFold({}, 'evaluation', false)), 'system', true),
    );
    expect(foldOpen('evaluation', groups, false)).toBe(false);
    expect(foldOpen('system', groups, false)).toBe(true);
  });

  it('opens what holds the page shown', () => {
    expect(foldOpen('system', { system: false }, true)).toBe(true);
    expect(foldOpen('access', {}, true)).toBe(true);
  });
});

describe('parseFolds', () => {
  it('ignores what it cannot read', () => {
    expect(parseFolds(null)).toEqual({});
    expect(parseFolds('nonsense')).toEqual({});
    expect(parseFolds('[true]')).toEqual({});
    expect(parseFolds('{"admin": "yes", "system": true}')).toEqual({ system: true });
  });

  it('drops folds the menu no longer has, such as the old settings and tools groups', () => {
    expect(parseFolds('{"admin": true, "settings": true, "tools": false}')).toEqual({
      admin: true,
    });
    // Storing a fold again leaves them out.
    expect(JSON.parse(storeFold(parseFolds('{"tools": true}'), 'access', true))).toEqual({
      access: true,
    });
  });
});

describe('pageUrl', () => {
  it('opens race control at the root', () => {
    expect(pageUrl('race')).toBe('/');
  });

  it('gives every other page a path of its own', () => {
    expect(pageUrl('results')).toBe('/results');
    expect(pageUrl('records')).toBe('/records');
    expect(pageUrl('connector_test')).toBe('/connector-test');
    expect(pageUrl('login_settings')).toBe('/login-settings');
    expect(pageUrl('browser_settings')).toBe('/browser-settings');
    expect(pageUrl('result_settings')).toBe('/result-settings');
    expect(pageUrl('network_settings')).toBe('/network-settings');
    expect(pageUrl('speech_settings')).toBe('/speech-settings');
  });
});

describe('placeFromPath of a page', () => {
  it('reads the page of a path', () => {
    expect(placeFromPath('/results').page).toBe('results');
    expect(placeFromPath('/records').page).toBe('records');
    expect(placeFromPath('/login').page).toBe('login');
    expect(placeFromPath('/race-profiles/').page).toBe('race_profiles');
  });

  it('opens the view chooser at /view and for a design it does not know', () => {
    expect(pageUrl('view_chooser')).toBe('/view');
    expect(placeFromPath('/view')).toEqual({ page: 'view_chooser', editor: null });
    expect(placeFromPath('/view/')).toEqual({ page: 'view_chooser', editor: null });
    expect(placeFromPath('/view/nonsense')).toEqual({ page: 'view_chooser', editor: null });
    expect(pageAllowed('view_chooser', null)).toBe(true);
    expect(isWidePage('view_chooser')).toBe(false);
  });

  it('opens the race without a valid page', () => {
    expect(placeFromPath('/').page).toBe('race');
    expect(placeFromPath('').page).toBe('race');
    expect(placeFromPath('/nonsense').page).toBe('race');
    expect(placeFromPath('/race_profiles').page).toBe('race');
  });

  it('reads back every page it writes', () => {
    for (const page of pages) {
      expect(placeFromPath(pageUrl(page)).page).toBe(page);
    }
  });
});

describe('tab paths', () => {
  it('opens the first tab of the extensions, the installed packages, at /extensions', () => {
    expect(pageUrl('extensions')).toBe('/extensions');
    expect(placeFromPath('/extensions')).toEqual({
      page: 'extensions',
      editor: null,
      tab: 'installed',
    });
    expect(pageUrl('extensions', null, 'installed')).toBe('/extensions/installed');
  });

  it('has no forms in the path of the installed packages', () => {
    for (const path of [
      '/extensions/installed',
      '/extensions/installed/new',
      '/extensions/installed/club/edit',
    ]) {
      expect(placeFromPath(path)).toEqual({ page: 'extensions', editor: null, tab: 'installed' });
    }
  });

  it('puts the tab into the path, before its forms', () => {
    expect(pageUrl('extensions', null, 'themes')).toBe('/extensions/themes');
    expect(pageUrl('extensions', { kind: 'new' }, 'themes')).toBe('/extensions/themes/new');
    expect(pageUrl('extensions', { kind: 'edit', id: 'club.v2' }, 'themes')).toBe(
      '/extensions/themes/club.v2/edit',
    );
    expect(pageUrl('extensions', { kind: 'copy', id: 'slotpilot-neon' }, 'themes')).toBe(
      '/extensions/themes/slotpilot-neon/copy',
    );
    expect(placeFromPath('/extensions/themes/')).toEqual({
      page: 'extensions',
      editor: null,
      tab: 'themes',
    });
    expect(placeFromPath('/extensions/themes/club%20colours/copy')).toEqual({
      page: 'extensions',
      editor: { kind: 'copy', id: 'club colours' },
      tab: 'themes',
    });
  });

  it('has a tab for the certificate designs, with the same forms', () => {
    expect(extensionTabs).toEqual(['installed', 'themes', 'certificates', 'layouts', 'plugins']);
    expect(pageUrl('extensions', null, 'certificates')).toBe('/extensions/certificates');
    expect(pageUrl('extensions', { kind: 'new' }, 'certificates')).toBe(
      '/extensions/certificates/new',
    );
    expect(pageUrl('extensions', { kind: 'edit', id: 'club-frame' }, 'certificates')).toBe(
      '/extensions/certificates/club-frame/edit',
    );
    expect(pageUrl('extensions', { kind: 'copy', id: 'club frame' }, 'certificates')).toBe(
      '/extensions/certificates/club%20frame/copy',
    );
    expect(placeFromPath('/extensions/certificates')).toEqual({
      page: 'extensions',
      editor: null,
      tab: 'certificates',
    });
    expect(placeFromPath('/extensions/certificates/club-frame/edit')).toEqual({
      page: 'extensions',
      editor: { kind: 'edit', id: 'club-frame' },
      tab: 'certificates',
    });
    expect(placeFromPath('/extensions/certificates/club-frame/password')).toEqual({
      page: 'extensions',
      editor: null,
      tab: 'certificates',
    });
  });

  it('has a tab for the layouts, whose editor only edits', () => {
    expect(pageUrl('extensions', null, 'layouts')).toBe('/extensions/layouts');
    expect(pageUrl('extensions', { kind: 'edit', id: 'club-tv' }, 'layouts')).toBe(
      '/extensions/layouts/club-tv/edit',
    );
    expect(placeFromPath('/extensions/layouts')).toEqual({
      page: 'extensions',
      editor: null,
      tab: 'layouts',
    });
    expect(placeFromPath('/extensions/layouts/club-tv/edit')).toEqual({
      page: 'extensions',
      editor: { kind: 'edit', id: 'club-tv' },
      tab: 'layouts',
    });
    // A copy is made on the tab itself.
    expect(placeFromPath('/extensions/layouts/club-tv/copy')).toEqual({
      page: 'extensions',
      editor: null,
      tab: 'layouts',
    });
  });

  it('has a tab for the plugins, without forms in the path', () => {
    expect(pageUrl('extensions', null, 'plugins')).toBe('/extensions/plugins');
    for (const path of [
      '/extensions/plugins',
      '/extensions/plugins/new',
      '/extensions/plugins/lap-board/edit',
    ]) {
      expect(placeFromPath(path)).toEqual({ page: 'extensions', editor: null, tab: 'plugins' });
    }
  });

  it('reads back every tab and form it writes', () => {
    const places = [
      { page: 'extensions', editor: null, tab: 'installed' },
      { page: 'extensions', editor: null, tab: 'themes' },
      { page: 'extensions', editor: { kind: 'new' }, tab: 'themes' },
      { page: 'extensions', editor: { kind: 'edit', id: 'club' }, tab: 'themes' },
      { page: 'extensions', editor: { kind: 'copy', id: 'standard' }, tab: 'themes' },
      { page: 'extensions', editor: null, tab: 'certificates' },
      { page: 'extensions', editor: { kind: 'new' }, tab: 'certificates' },
      { page: 'extensions', editor: { kind: 'edit', id: 'club.v2' }, tab: 'certificates' },
      { page: 'extensions', editor: { kind: 'copy', id: 'club-frame' }, tab: 'certificates' },
      { page: 'extensions', editor: null, tab: 'layouts' },
      { page: 'extensions', editor: { kind: 'edit', id: 'club-tv' }, tab: 'layouts' },
      { page: 'extensions', editor: null, tab: 'plugins' },
    ] as const;
    for (const place of places) {
      expect(placeFromPath(pageUrl(place.page, place.editor, place.tab))).toEqual(place);
    }
  });

  it('shows the first tab for a tab it does not know, the table for a form', () => {
    expect(placeFromPath('/extensions/wizards')).toEqual({
      page: 'extensions',
      editor: null,
      tab: 'installed',
    });
    for (const path of [
      '/extensions/themes/club',
      '/extensions/themes/club/password',
      '/extensions/themes/%E0/edit',
      '/extensions/themes/a/b/c/edit',
      '/extensions/themes//b/edit',
    ]) {
      expect(placeFromPath(path)).toEqual({ page: 'extensions', editor: null, tab: 'themes' });
    }
  });

  it('names a part of a package by its two parts in the path', () => {
    const place = {
      page: 'extensions',
      editor: { kind: 'edit', id: 'club/layout' },
      tab: 'layouts',
    } as const;
    expect(pageUrl(place.page, place.editor, place.tab)).toBe(
      '/extensions/layouts/club/layout/edit',
    );
    expect(placeFromPath('/extensions/layouts/club/layout/edit')).toEqual(place);
    // Each part encoded; a built-in theme's id stays one part.
    expect(pageUrl('extensions', { kind: 'copy', id: 'a b/c' }, 'themes')).toBe(
      '/extensions/themes/a%20b/c/copy',
    );
    expect(placeFromPath('/extensions/themes/a%20b/c/copy')).toEqual({
      page: 'extensions',
      editor: { kind: 'copy', id: 'a b/c' },
      tab: 'themes',
    });
    expect(placeFromPath('/extensions/themes/slotpilot-neon/copy')).toEqual({
      page: 'extensions',
      editor: { kind: 'copy', id: 'slotpilot-neon' },
      tab: 'themes',
    });
    // Pages without tabs take an id of one part only.
    expect(placeFromPath('/drivers/a/b/edit')).toEqual({ page: 'drivers', editor: null });
  });

  it('gives pages without tabs none', () => {
    expect(pageUrl('users', null, 'themes')).toBe('/users');
    expect(placeFromPath('/users')).toEqual({ page: 'users', editor: null });
  });
});

describe('editor paths', () => {
  it('gives the form for a new entry a path of its own', () => {
    expect(pageUrl('cars', { kind: 'new' })).toBe('/cars/new');
    expect(placeFromPath('/cars/new')).toEqual({ page: 'cars', editor: { kind: 'new' } });
  });

  it('puts the action after the id', () => {
    expect(pageUrl('cars', { kind: 'edit', id: '5711' })).toBe('/cars/5711/edit');
    expect(pageUrl('race_profiles', { kind: 'copy', id: 'short' })).toBe(
      '/race-profiles/short/copy',
    );
    expect(pageUrl('users', { kind: 'password', id: '3' })).toBe('/users/3/password');
    expect(pageUrl('api_tokens', { kind: 'new' })).toBe('/api-tokens/new');
    expect(placeFromPath('/api-tokens/1/edit')).toEqual({ page: 'api_tokens', editor: null });
    expect(placeFromPath('/drivers/12/edit/')).toEqual({
      page: 'drivers',
      editor: { kind: 'edit', id: '12' },
    });
  });

  it('escapes ids, which may have dots and spaces', () => {
    const editor = { kind: 'edit', id: 'long race v1.2' } as const;
    const url = pageUrl('track_profiles', editor);
    expect(url).toBe('/track-profiles/long%20race%20v1.2/edit');
    expect(placeFromPath(url)).toEqual({ page: 'track_profiles', editor });
  });

  it('shows the table for a path of a list page it does not know', () => {
    const paths = [
      '/cars/5711',
      '/cars/5711/copy',
      '/drivers//edit',
      '/cars/a/b/edit',
      '/users/%E0/password',
    ];
    for (const path of paths) {
      expect(placeFromPath(path)).toEqual({ page: path.split('/')[1], editor: null });
    }
  });

  it('has no forms on other pages', () => {
    expect(pageUrl('records', { kind: 'new' })).toBe('/records');
    expect(placeFromPath('/records/new')).toEqual({ page: 'race', editor: null });
  });

  it('opens the statistics of a driver, car or team by their own paths', () => {
    expect(isWidePage('statistics')).toBe(true);
    expect(pageAllowed('statistics', null)).toBe(true);
    expect(pageUrl('statistics')).toBe('/statistics');
    expect(pageUrl('statistics', { kind: 'driver', id: '7' })).toBe('/statistics/7/driver');
    expect(pageUrl('statistics', { kind: 'new' })).toBe('/statistics');
    expect(placeFromPath('/statistics/3/car')).toEqual({
      page: 'statistics',
      editor: { kind: 'car', id: '3' },
    });
    expect(placeFromPath('/statistics/4/team').editor).toEqual({ kind: 'team', id: '4' });
    expect(placeFromPath('/statistics/4/edit')).toEqual({ page: 'statistics', editor: null });
  });

  it('opens a race day, a series and a plan below their tabs', () => {
    expect(isWidePage('race_days')).toBe(true);
    expect(pageAllowed('race_days', null)).toBe(true);
    expect(pageUrl('race_days')).toBe('/race-days');
    expect(placeFromPath('/race-days')).toEqual({
      page: 'race_days',
      editor: null,
      tab: 'dates',
    });
    expect(pageUrl('race_days', { kind: 'new' }, 'series')).toBe('/race-days/series/new');
    const places = [
      ['/race-days/dates/12/start', 'dates', { kind: 'start', id: '12' }],
      ['/race-days/dates/12/view', 'dates', { kind: 'view', id: '12' }],
      ['/race-days/series/3/certificates', 'series', { kind: 'certificates', id: '3' }],
      ['/race-days/series/3/import', 'series', { kind: 'import', id: '3' }],
      ['/race-days/series/new/import', 'series', { kind: 'import', id: 'new' }],
      ['/race-days/plans/2/edit', 'plans', { kind: 'edit', id: '2' }],
    ] as const;
    for (const [path, tab, editor] of places) {
      expect(placeFromPath(path)).toEqual({ page: 'race_days', tab, editor });
      expect(pageUrl('race_days', editor, tab)).toBe(path);
    }
    expect(placeFromPath('/race-days/plans/2/start').editor).toBeNull();
    // Only a part of a package has an id of two parts.
    expect(placeFromPath('/race-days/dates/1/2/view').editor).toBeNull();
  });

  it('opens what the paths of the series and race evenings pages named', () => {
    const now = (path: string) => {
      const { page, editor, tab } = placeFromPath(path);
      return pageUrl(page, editor, tab);
    };
    expect(now('/series')).toBe('/race-days/series');
    expect(now('/series/')).toBe('/race-days/series');
    expect(now('/series/new')).toBe('/race-days/series/new');
    expect(now('/series/3/view')).toBe('/race-days/series/3/view');
    expect(now('/evenings')).toBe('/race-days/dates');
    expect(now('/evenings/7/view')).toBe('/race-days/dates/7/view');
    expect(now('/evenings/7/certificates')).toBe('/race-days/dates/7/certificates');
    // The forms there were those of the templates.
    expect(now('/evenings/new')).toBe('/race-days/plans/new');
    expect(now('/evenings/2/edit')).toBe('/race-days/plans/2/edit');
  });

  it('shows a saved result under a path of its own, without a form for a new one', () => {
    expect(pageUrl('results', { kind: 'view', id: '42' })).toBe('/results/42/view');
    expect(placeFromPath('/results/42/view')).toEqual({
      page: 'results',
      editor: { kind: 'view', id: '42' },
    });
    expect(pageUrl('results', { kind: 'certificates', id: '42' })).toBe('/results/42/certificates');
    expect(placeFromPath('/results/42/certificates')).toEqual({
      page: 'results',
      editor: { kind: 'certificates', id: '42' },
    });
    expect(pageUrl('results', { kind: 'new' })).toBe('/results');
    expect(placeFromPath('/results/new')).toEqual({ page: 'results', editor: null });
  });

  it('reads back every form it writes', () => {
    const editors = [
      ['drivers', { kind: 'new' }],
      ['drivers', { kind: 'edit', id: '1' }],
      ['race_profiles', { kind: 'copy', id: 'a.b' }],
      ['users', { kind: 'password', id: '7' }],
      ['api_tokens', { kind: 'new' }],
    ] as const;
    for (const [page, editor] of editors) {
      expect(placeFromPath(pageUrl(page, editor))).toEqual({ page, editor });
    }
  });

  it('compares forms', () => {
    expect(sameEditor(null, null)).toBe(true);
    expect(sameEditor({ kind: 'new' }, null)).toBe(false);
    expect(sameEditor({ kind: 'new' }, { kind: 'new' })).toBe(true);
    expect(sameEditor({ kind: 'edit', id: '1' }, { kind: 'edit', id: '1' })).toBe(true);
    expect(sameEditor({ kind: 'edit', id: '1' }, { kind: 'copy', id: '1' })).toBe(false);
    expect(sameEditor({ kind: 'edit', id: '1' }, { kind: 'edit', id: '2' })).toBe(false);
  });
});

describe('isWidePage', () => {
  it('gives the list pages the whole width', () => {
    for (const page of [
      'results',
      'log',
      'lap_log',
      'command_log',
      'drivers',
      'teams',
      'cars',
      'race_profiles',
      'track_profiles',
      'users',
      'api_tokens',
      'extensions',
    ] as const) {
      expect(isWidePage(page)).toBe(true);
    }
  });

  it('keeps the race and the forms of settings at a readable width', () => {
    for (const page of [
      'race',
      'login_settings',
      'browser_settings',
      'network_settings',
      'result_settings',
      'account',
      'login',
    ] as const) {
      expect(isWidePage(page)).toBe(false);
    }
  });
});
