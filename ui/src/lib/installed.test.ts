import { describe, expect, it } from 'vitest';
import type { Extension, ExtensionPart, Plugin, ThemeSummary } from './api';
import { translate, type Language, type MessageKey, type Params } from './i18n';
import {
  contentsText,
  deleteDetail,
  installedRows,
  mayRemoveParts,
  packageActions,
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

describe('the presets that show a view of a package', () => {
  const club = extension('club', [
    ['layout', 'TV'],
    ['plugin', 'Board'],
    ['theme', 'Day'],
    ['certificate', 'Frame'],
  ]);
  const preset = (name: string, design: unknown) => ({ name, settings: { design } });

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
    expect(presetsUsing(club.parts, presets)).toEqual(['Big screen', 'Board', 'Split board']);
  });

  it('are those of the parts given only', () => {
    const presets = [preset('Big screen', 'club/layout-0'), preset('Board', 'club/plugin-1.x')];
    expect(presetsUsing([club.parts[1]], presets)).toEqual(['Board']);
    expect(presetsUsing([club.parts[2]], presets)).toEqual([]);
  });

  it('are named before the package is deleted, falling back to the standard view', () => {
    const inUse = {
      themes: { display: null, interface: null },
      certificate: null,
      presets: [preset('Big screen', 'club/layout-0')],
    };
    expect(deleteDetail(t, club, inUse)).toBe(
      'It removes 1 theme (Day), 1 layout (TV), 1 certificate design (Frame), 1 plugin (Board). ' +
        'The preset “Big screen” shows a view from it and falls back to the standard view, ' +
        '“TV big screen”, afterwards.',
    );
    const two = { ...inUse, presets: [...inUse.presets, preset('Board', 'club/plugin-1')] };
    expect(deleteDetail(tIn('de'), club, two)).toBe(
      'Gelöscht werden 1 Theme (Day), 1 Layout (TV), 1 Urkunden-Design (Frame), 1 Plugin (Board). ' +
        'Die Presets „Big screen“, „Board“ zeigen eine Ansicht daraus und zeigen danach die ' +
        'Standardansicht „TV-Großbild“.',
    );
  });
});

describe('removing a part of a package made here', () => {
  const none = { themes: { display: null, interface: null }, certificate: null, presets: [] };

  it('is offered for packages made here without a problem only', () => {
    const own = extension('club', [['theme', 'Day']], { own: true });
    expect(mayRemoveParts({ extension: own, builtin: false })).toBe(true);
    expect(mayRemoveParts({ extension: { ...own, own: false }, builtin: false })).toBe(false);
    const problem = { code: 'missing_file', detail: 'x' } as Extension['problem'];
    expect(mayRemoveParts({ extension: { ...own, problem }, builtin: false })).toBe(false);
    expect(mayRemoveParts({ extension: own, builtin: true })).toBe(false);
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

  it('asks whether the whole package goes with its last part', () => {
    const club = extension('club', [['layout', 'TV']]);
    const question = removePartQuestion(tIn('de'), club, club.parts[0], none);
    expect(question.text).toBe('„TV“ ist der letzte Teil von „club“. Paket löschen?');
    expect(question.detail).toBe(deleteDetail(tIn('de'), club, none));
    expect(question.deletePackage).toBe(true);
    expect(question.danger).toBe(true);
  });
});
