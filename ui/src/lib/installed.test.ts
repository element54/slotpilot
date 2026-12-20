import { describe, expect, it } from 'vitest';
import type { Extension, ExtensionPart, Plugin, ThemeSummary } from './api';
import { translate, type Language, type MessageKey, type Params } from './i18n';
import {
  contentsText,
  deleteDetail,
  installedRows,
  mayRemoveParts,
  packageActions,
  rowKey,
  rowStatus,
  packagePlugins,
  packageStatus,
  partTab,
  presetsUsing,
  removePartQuestion,
} from './installed';

const tIn = (language: Language) => (key: MessageKey, params?: Params) =>
  translate(language, key, params);
const t = tIn('en');

function extension(
  id: string,
  parts: [ExtensionPart['kind'], string][] = [],
  changes: Partial<Extension> = {},
): Extension {
  const count = (kind: ExtensionPart['kind']) => parts.filter(([each]) => each === kind).length;
  return {
    id,
    name: id,
    version: '1.0.0',
    author: null,
    description: null,
    api: 1,
    size_bytes: 2048,
    parts: parts.map(([kind, name], index) => ({ id: `${id}/${kind}-${index}`, kind, name })),
    counts: {
      themes: count('theme'),
      layouts: count('layout'),
      certificates: count('certificate'),
      plugins: count('plugin'),
    },
    own: false,
    plugins_approved: false,
    ...changes,
  };
}

const builtins: ThemeSummary[] = [
  { id: 'standard', name: 'Standard', version: null, builtin: true, own: false },
  { id: 'slotpilot-neon', name: 'Neon', version: '1.0.0', builtin: true, own: false },
  { id: 'club/theme', name: 'Club', version: '1.0.0', builtin: false, own: true },
];

describe('the rows of the Installed tab', () => {
  it('lists the packages, then the themes built in, which are packages too', () => {
    const rows = installedRows([extension('club', [['theme', 'Club']])], builtins, t);
    expect(rows.map((row) => [row.extension.id, row.builtin])).toEqual([
      ['club', false],
      ['standard', true],
      ['slotpilot-neon', true],
    ]);
    const neon = rows[2].extension;
    expect(neon.name).toBe('Neon');
    expect(neon.parts).toEqual([{ id: 'slotpilot-neon', kind: 'theme', name: 'Neon' }]);
    expect(neon.counts).toEqual({ themes: 1, layouts: 0, certificates: 0, plugins: 0 });
    // The names of the built-in themes are those of the UI.
    expect(installedRows([], builtins, tIn('de'))[0].extension.name).toBe('Standard');
  });

  it('exports and deletes a package, and only exports one built in', () => {
    const [club, standard] = installedRows([extension('club', [['theme', 'Club']])], builtins, t);
    expect(packageActions(club)).toEqual(['details', 'export', 'delete']);
    expect(packageActions(standard)).toEqual(['details', 'export']);
  });

  it('keeps a package folder under the id of a theme built in apart from it', () => {
    // The service leaves such a folder aside: the theme built in is what
    // it exports, and it deletes neither.
    const rows = installedRows([extension('slotpilot-neon', [['theme', 'Old neon']])], builtins, t);
    expect(rows.map(rowKey)).toEqual([
      'slotpilot-neon',
      'builtin:standard',
      'builtin:slotpilot-neon',
    ]);
    const [folder, , neon] = rows;
    expect(folder.underBuiltin).toBe(true);
    expect(neon.underBuiltin).toBe(false);
    expect(packageActions(folder)).toEqual(['details']);
    expect(mayRemoveParts({ ...folder, extension: { ...folder.extension, own: true } })).toBe(
      false,
    );
    expect(rowStatus(folder, [])).toBe('under_builtin');
    expect(rowStatus(rows[1], [])).toBe('ok');
  });
});

describe('what a package holds', () => {
  it('counts its parts by kind, in the order of the manifest’s lists', () => {
    const bundle = extension('club', [
      ['theme', 'Day'],
      ['theme', 'Night'],
      ['layout', 'TV'],
      ['plugin', 'Board'],
    ]);
    expect(contentsText(t, bundle.counts)).toBe('2 themes, 1 layout, 1 plugin');
    expect(contentsText(t, extension('frame', [['certificate', 'Frame']]).counts)).toBe(
      '1 certificate design',
    );
    expect(contentsText(tIn('de'), bundle.counts)).toBe('2 Themes, 1 Layout, 1 Plugin');
  });

  it('says so when no part can be read', () => {
    expect(contentsText(t, extension('mess').counts)).toBe('Unknown');
  });

  it('opens the tab of a part’s kind', () => {
    expect(partTab('theme')).toBe('themes');
    expect(partTab('layout')).toBe('layouts');
    expect(partTab('certificate')).toBe('certificates');
    expect(partTab('plugin')).toBe('plugins');
  });

  it('knows the plugins of a package', () => {
    const plugins = [{ package: 'club' }, { package: 'other' }, { package: 'club' }] as Plugin[];
    expect(packagePlugins('club', plugins)).toEqual([plugins[0], plugins[2]]);
  });
});

describe('the state of a package', () => {
  const problem = { code: 'bad_manifest', detail: 'not JSON' } as const;

  it('names a problem first, then a package not loaded, then plugins not approved', () => {
    const broken = extension('broken', [], { problem });
    const unknown = extension('future');
    const plugged = extension('club', [['plugin', 'Board']]);
    const others = [broken, unknown];
    expect(packageStatus(broken, others)).toBe('problem');
    expect(packageStatus(unknown, others)).toBe('not_loaded');
    expect(packageStatus(plugged, others)).toBe('unapproved');
    expect(packageStatus({ ...plugged, plugins_approved: true }, others)).toBe('ok');
    expect(packageStatus(extension('club', [['theme', 'Club']]), others)).toBe('ok');
  });
});

describe('the question before a package is deleted', () => {
  const none = { themes: { display: null, interface: null }, certificate: null, presets: [] };

  it('names what it removes, by kind', () => {
    const bundle = extension('club', [
      ['theme', 'Day'],
      ['theme', 'Night'],
      ['layout', 'TV'],
    ]);
    expect(deleteDetail(t, bundle, none)).toBe('It removes 2 themes (Day, Night), 1 layout (TV).');
    expect(deleteDetail(tIn('de'), bundle, none)).toBe(
      'Gelöscht werden 2 Themes (Day, Night), 1 Layout (TV).',
    );
  });

  it('removes a folder whose parts cannot be read as a whole', () => {
    expect(deleteDetail(t, extension('mess'), none)).toBe('It removes the whole folder.');
  });

  it('warns of a theme chosen for an area and of the certificate design chosen', () => {
    const bundle = extension('club', [
      ['theme', 'Day'],
      ['theme', 'Night'],
      ['certificate', 'Frame'],
    ]);
    const inUse = {
      themes: { display: 'club/theme-0', interface: 'club/theme-1' },
      certificate: 'club/certificate-2',
      presets: [],
    };
    expect(deleteDetail(t, bundle, inUse)).toBe(
      'It removes 2 themes (Day, Night), 1 certificate design (Frame). ' +
        'The display uses the theme “Day” and shows the standard look afterwards. ' +
        'The interface uses the theme “Night” and shows the standard look afterwards. ' +
        'Certificates are printed with “Frame”; afterwards they are offered in Classic.',
    );
    const both = { ...none, themes: { display: 'club/theme-0', interface: 'club/theme-0' } };
    expect(deleteDetail(t, bundle, both)).toBe(
      'It removes 2 themes (Day, Night), 1 certificate design (Frame). ' +
        'The display and the interface use the theme “Day” and show the standard look afterwards.',
    );
  });
});

describe('the presets that lose a view or theme of a package', () => {
  const club = extension('club', [
    ['layout', 'TV'],
    ['plugin', 'Board'],
    ['theme', 'Day'],
    ['certificate', 'Frame'],
  ]);
  const preset = (name: string, design: unknown, theme?: unknown) => ({
    name,
    settings: theme === undefined ? { design } : { design, theme },
  });
  const view = (name: string) => ({ name, view: true, theme: false });
  const look = (name: string) => ({ name, view: false, theme: true });
  const both = (name: string) => ({ name, view: true, theme: true });

  it('are those naming one of its layouts or a view of one of its plugins', () => {
    const presets = [
      preset('Big screen', 'club/layout-0'),
      preset('Board', 'club/plugin-1'),
      preset('Split board', 'club/plugin-1.split'),
      preset('Lobby', 'slotpilot-tv'),
      preset('Other club', 'other/layout-0'),
      preset('Longer id', 'club/layout-00'),
      preset('Theme id', 'club/theme-2'),
      preset('Design id', 'club/certificate-3'),
      preset('No view', undefined),
      { name: 'No settings', settings: {} },
    ];
    expect(presetsUsing(club.parts, presets)).toEqual([
      view('Big screen'),
      view('Board'),
      view('Split board'),
    ]);
  });

  it('are those naming one of its themes as their own, once with both', () => {
    const presets = [
      preset('Day', 'slotpilot-tv', 'club/theme-2'),
      preset('Day board', 'club/plugin-1', 'club/theme-2'),
      preset('Standard', 'slotpilot-tv', 'standard'),
      preset('As set', 'slotpilot-tv', null),
      preset('Other theme', 'slotpilot-tv', 'other/theme-2'),
      preset('Longer id', 'slotpilot-tv', 'club/theme-20'),
      preset('Layout id', 'slotpilot-tv', 'club/layout-0'),
      preset('Old scheme', 'slotpilot-tv', 'dark'),
    ];
    expect(presetsUsing(club.parts, presets)).toEqual([look('Day'), both('Day board')]);
  });

  it('are those of the parts given only', () => {
    const presets = [
      preset('Big screen', 'club/layout-0'),
      preset('Board', 'club/plugin-1.x'),
      preset('Day', 'club/layout-0', 'club/theme-2'),
    ];
    expect(presetsUsing([club.parts[1]], presets)).toEqual([view('Board')]);
    expect(presetsUsing([club.parts[2]], presets)).toEqual([look('Day')]);
    expect(presetsUsing([club.parts[3]], presets)).toEqual([]);
  });

  const inUse = (...presets: ReturnType<typeof preset>[]) => ({
    themes: { display: null, interface: null },
    certificate: null,
    presets,
  });
  const removed =
    'It removes 1 theme (Day), 1 layout (TV), 1 certificate design (Frame), 1 plugin (Board). ';
  const gelöscht =
    'Gelöscht werden 1 Theme (Day), 1 Layout (TV), 1 Urkunden-Design (Frame), 1 Plugin (Board). ';

  it('are named before the package is deleted, falling back to the standard view', () => {
    expect(deleteDetail(t, club, inUse(preset('Big screen', 'club/layout-0')))).toBe(
      removed +
        'The preset “Big screen” shows a view from it and falls back to the standard view, ' +
        '“TV big screen”, afterwards.',
    );
    const two = inUse(preset('Big screen', 'club/layout-0'), preset('Board', 'club/plugin-1'));
    expect(deleteDetail(tIn('de'), club, two)).toBe(
      gelöscht +
        'Die Presets „Big screen“, „Board“ zeigen eine Ansicht daraus und zeigen danach die ' +
        'Standardansicht „TV-Großbild“.',
    );
  });

  it('are named before the package is deleted, falling back to the theme set for all displays', () => {
    expect(deleteDetail(t, club, inUse(preset('Day', 'slotpilot-tv', 'club/theme-2')))).toBe(
      removed +
        'The preset “Day” uses a theme from it and falls back to the theme set for all displays ' +
        'afterwards.',
    );
    const two = inUse(
      preset('Day', 'slotpilot-tv', 'club/theme-2'),
      preset('Tower', 'slotpilot-tower', 'club/theme-2'),
    );
    expect(deleteDetail(tIn('de'), club, two)).toBe(
      gelöscht +
        'Die Presets „Day“, „Tower“ nutzen ein Theme daraus und zeigen danach das für alle ' +
        'Anzeigen eingestellte Theme.',
    );
  });

  it('are named once with both fallbacks when they lose a view and a theme', () => {
    const mixed = inUse(
      preset('Big screen', 'club/layout-0'),
      preset('Day', 'slotpilot-tv', 'club/theme-2'),
      preset('Day board', 'club/plugin-1', 'club/theme-2'),
      preset('Lobby', 'slotpilot-tv'),
    );
    expect(deleteDetail(t, club, mixed)).toBe(
      removed +
        'The preset “Big screen” shows a view from it and falls back to the standard view, ' +
        '“TV big screen”, afterwards. ' +
        'The preset “Day” uses a theme from it and falls back to the theme set for all displays ' +
        'afterwards. ' +
        'The preset “Day board” shows a view and uses a theme from it and falls back to the ' +
        'standard view, “TV big screen”, in the theme set for all displays afterwards.',
    );
    const two = inUse(
      preset('Day board', 'club/plugin-1', 'club/theme-2'),
      preset('Day TV', 'club/layout-0', 'club/theme-2'),
    );
    expect(deleteDetail(t, club, two)).toBe(
      removed +
        'The presets “Day board”, “Day TV” show a view and use a theme from it and fall back to ' +
        'the standard view, “TV big screen”, in the theme set for all displays afterwards.',
    );
    expect(deleteDetail(tIn('de'), club, two)).toBe(
      gelöscht +
        'Die Presets „Day board“, „Day TV“ zeigen eine Ansicht und nutzen ein Theme daraus und ' +
        'zeigen danach die Standardansicht „TV-Großbild“ im für alle Anzeigen eingestellten Theme.',
    );
    expect(deleteDetail(tIn('de'), club, inUse(two.presets[0]))).toBe(
      gelöscht +
        'Das Preset „Day board“ zeigt eine Ansicht und nutzt ein Theme daraus und zeigt danach ' +
        'die Standardansicht „TV-Großbild“ im für alle Anzeigen eingestellten Theme.',
    );
  });
});

describe('removing a part of a package made here', () => {
  const none = { themes: { display: null, interface: null }, certificate: null, presets: [] };

  it('is offered for packages made here without a problem only', () => {
    const own = extension('club', [['theme', 'Day']], { own: true });
    expect(mayRemoveParts({ extension: own, builtin: false, underBuiltin: false })).toBe(true);
    expect(
      mayRemoveParts({ extension: { ...own, own: false }, builtin: false, underBuiltin: false }),
    ).toBe(false);
    const problem = { code: 'missing_file', detail: 'x' } as Extension['problem'];
    expect(
      mayRemoveParts({ extension: { ...own, problem }, builtin: false, underBuiltin: false }),
    ).toBe(false);
    expect(mayRemoveParts({ extension: own, builtin: true, underBuiltin: false })).toBe(false);
  });

  it('asks about the part, its files and what in use goes with it', () => {
    const club = extension('club', [
      ['theme', 'Day'],
      ['layout', 'TV'],
    ]);
    const [day] = club.parts;
    const question = removePartQuestion(t, club, day, {
      ...none,
      themes: { display: day.id, interface: null },
    });
    expect(question.text).toBe('Remove “Day” from the package “club”?');
    expect(question.detail).toBe(
      'Its files go with it. The display uses the theme “Day” and shows the standard look afterwards.',
    );
    expect(question.confirm).toBe('Remove');
    expect(question.deletePackage).toBe(false);
  });

  it('names the presets that show the part removed', () => {
    const club = extension('club', [
      ['theme', 'Day'],
      ['layout', 'TV'],
    ]);
    const question = removePartQuestion(t, club, club.parts[1], {
      ...none,
      presets: [{ name: 'Lobby', settings: { design: 'club/layout-1' } }],
    });
    expect(question.detail).toBe(
      'Its files go with it. The preset “Lobby” shows a view from it and falls back to the ' +
        'standard view, “TV big screen”, afterwards.',
    );
  });

  it('names the presets whose theme is the part removed', () => {
    const club = extension('club', [
      ['theme', 'Day'],
      ['layout', 'TV'],
    ]);
    const question = removePartQuestion(t, club, club.parts[0], {
      ...none,
      presets: [
        { name: 'Lobby', settings: { design: 'club/layout-1', theme: 'club/theme-0' } },
        { name: 'Tower', settings: { design: 'slotpilot-tower', theme: 'club/theme-0' } },
      ],
    });
    expect(question.detail).toBe(
      'Its files go with it. The presets “Lobby”, “Tower” use a theme from it and fall back to ' +
        'the theme set for all displays afterwards.',
    );
  });

  it('asks whether the whole package goes with its last part', () => {
    const club = extension('club', [['layout', 'TV']]);
    const question = removePartQuestion(tIn('de'), club, club.parts[0], none);
    expect(question.text).toBe('„TV“ ist der letzte Teil von „club“. Paket löschen?');
    expect(question.detail).toBe(deleteDetail(tIn('de'), club, none));
    expect(question.deletePackage).toBe(true);
    expect(question.danger).toBe(true);
  });
});
