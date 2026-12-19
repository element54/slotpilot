import { describe, expect, it, vi } from 'vitest';
import {
  ApiError,
  type Extension,
  type ExtensionPart,
  type UploadedExtension,
  type Plugin,
  type PluginLogEntry,
} from './api';
import type { UploadOutcome } from './extensions';
import type { FormDescription } from './form/described';
import { translate, type MessageKey, type Params } from './i18n';
import { EDIT_MIN_WIDTH } from './layoutEditor';
import {
  LOG_ENTRIES,
  appendLog,
  approvalItems,
  approvalNotice,
  brought,
  canSwitchOn,
  logAfter,
  logPlace,
  mayChangeAt,
  letRun,
  offerApproval,
  pluginActions,
  runs,
  settingsForm,
  settingsRefusal,
  settingsToSend,
} from './plugins';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const form = [
  { type: 'text', key: 'club', label: 'Club', max_length: 40 },
  { type: 'text', key: 'motto', label: 'Motto' },
  { type: 'number', key: 'rows', label: 'Rows', default: 8, min: 2, max: 20, step: 2 },
  {
    type: 'group',
    key: 'look',
    label: 'Look',
    fields: [{ type: 'switch', key: 'dark', label: 'Dark' }],
  },
] satisfies FormDescription;

function plugin(id: string, changes: Partial<Plugin> = {}): Plugin {
  return {
    id,
    package: id.split('/')[0] ?? id,
    name: id,
    version: '1.0.0',
    enabled: true,
    approved: false,
    checksum: 'a'.repeat(64),
    settings: {},
    plugin: {
      role: 'read',
      features: [],
      settings: form,
      views: [
        {
          id,
          title: { en: 'Lap board', de: 'Rundentafel' },
          module: 'web/board.js',
          shape: 'wide',
          lanes: true,
          settings: [],
        },
        {
          id: `${id}.split`,
          name: 'split',
          title: 'Split board',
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
          title: { en: 'Last laps', de: 'Letzte Runden' },
          module: 'web/laps.js',
          size: { min: [2, 1], preferred: [4, 3] },
          lanes: true,
          settings: [],
        },
      ],
    },
    ...changes,
  };
}

const problem = { code: 'bad_manifest', detail: 'not JSON', file: 'extension.json' } as const;
const broken = plugin('broken', { plugin: null, checksum: null, problem });

describe('what the tab offers', () => {
  const wide = EDIT_MIN_WIDTH;
  const narrow = EDIT_MIN_WIDTH - 1;

  it('changes settings only on a wide screen; export and delete are on the Installed tab', () => {
    expect(mayChangeAt(wide)).toBe(true);
    expect(mayChangeAt(narrow)).toBe(false);
    expect(pluginActions(plugin('board'), wide)).toEqual(['settings', 'log']);
    expect(pluginActions(plugin('board'), narrow)).toEqual(['log']);
  });

  it('has settings only for a plugin that has a form and no problem', () => {
    const plain = plugin('plain');
    plain.plugin!.settings = [];
    expect(pluginActions(plain, wide)).toEqual(['log']);
    expect(pluginActions(broken, wide)).toEqual(['log']);
  });

  it('switches on only a plugin it can read', () => {
    expect(canSwitchOn(plugin('board'))).toBe(true);
    expect(canSwitchOn(broken)).toBe(false);
  });
});

describe('what a plugin brings', () => {
  it('names its views and blocks in the language of the page', () => {
    expect(brought(plugin('board'), 'de')).toEqual({
      views: ['Rundentafel', 'Split board'],
      blocks: ['Letzte Runden'],
    });
    expect(brought(plugin('board'), 'fr')).toEqual({
      views: ['Lap board', 'Split board'],
      blocks: ['Last laps'],
    });
    expect(brought(broken, 'en')).toEqual({ views: [], blocks: [] });
  });
});

describe('the settings', () => {
  it('reads the form of a plugin, none for one with a problem', () => {
    expect(settingsForm(plugin('board'))).toEqual(form);
    expect(settingsForm(broken)).toEqual([]);
  });

  it('sends the values given, the empty ones left out', () => {
    expect(settingsToSend(form, { club: 'Slot club', motto: '', rows: null, dark: true })).toEqual({
      club: 'Slot club',
      dark: true,
    });
    expect(settingsToSend(form, { club: '', motto: 'Fast', rows: 4, dark: false })).toEqual({
      motto: 'Fast',
      rows: 4,
      dark: false,
    });
  });

  const refused = (field: string, reason: string) =>
    new ApiError('plugin_settings_invalid', undefined, { field, reason });

  it('tells a refusal at its field, in the words of the form', () => {
    expect(settingsRefusal(refused('club', 'too_long'), form, t, 'en')).toEqual({
      field: 'club',
      text: 'At most 40 characters.',
    });
    expect(settingsRefusal(refused('rows', 'above_max'), form, t, 'en')).toEqual({
      field: 'rows',
      text: 'At most 20.',
    });
    expect(settingsRefusal(refused('rows', 'below_min'), form, t, 'en')?.text).toBe('At least 2.');
    expect(settingsRefusal(refused('rows', 'step'), form, t, 'en')?.text).toBe(
      'Only in steps of 2.',
    );
    expect(settingsRefusal(refused('club', 'required'), form, t, 'en')?.text).toBe('Required.');
    // A text without its own limit has the service's.
    expect(settingsRefusal(refused('motto', 'too_long'), form, t, 'de')?.text).toBe(
      translate('en', 'form.problem.too_long', { max: '10000' }),
    );
  });

  it('has words of its own for a value of the wrong kind and a key not known', () => {
    expect(settingsRefusal(refused('dark', 'wrong_type'), form, t, 'en')).toEqual({
      field: 'dark',
      text: t('plugins.problem.wrong_type'),
    });
    expect(settingsRefusal(refused('gone', 'unknown_key'), form, t, 'en')).toEqual({
      field: 'gone',
      text: t('plugins.problem.unknown_key'),
    });
  });

  it('says only that a value is not taken for a reason it does not know', () => {
    expect(settingsRefusal(refused('club', 'too_loud'), form, t, 'en')?.text).toBe(
      t('api_error.plugin_settings_invalid'),
    );
    // A limit the form no longer has.
    expect(settingsRefusal(refused('dark', 'above_max'), form, t, 'en')?.text).toBe(
      t('api_error.plugin_settings_invalid'),
    );
  });

  it('is no refusal of a value for any other error', () => {
    expect(settingsRefusal(new ApiError('plugin_unusable'), form, t, 'en')).toBeNull();
    expect(settingsRefusal(new Error('offline'), form, t, 'en')).toBeNull();
    const fieldless = new ApiError('plugin_settings_invalid', undefined, { reason: 'required' });
    expect(settingsRefusal(fieldless, form, t, 'en')).toBeNull();
  });
});

describe('the log', () => {
  function entry(n: number, changes: Partial<PluginLogEntry> = {}): PluginLogEntry {
    return { n, at: '2026-12-19T18:04:05Z', level: 'info', text: `line ${n}`, ...changes };
  }

  it('asks for what came after the last entry', () => {
    expect(logAfter([])).toBeUndefined();
    expect(logAfter([entry(1), entry(2)])).toBe(2);
  });

  it('adds what came, keeping the last entries the service keeps', () => {
    expect(appendLog([entry(1)], [entry(2), entry(3)]).map((each) => each.n)).toEqual([1, 2, 3]);
    const full = Array.from({ length: LOG_ENTRIES }, (_, index) => entry(index + 1));
    const next = appendLog(full, [entry(LOG_ENTRIES + 1)]);
    expect(next).toHaveLength(LOG_ENTRIES);
    expect(next[0].n).toBe(2);
    expect(next.at(-1)?.n).toBe(LOG_ENTRIES + 1);
  });

  it('never shows an entry twice', () => {
    expect(appendLog([entry(1), entry(2)], [entry(2), entry(3)]).map((each) => each.n)).toEqual([
      1, 2, 3,
    ]);
  });

  it('names the place in the file an entry is about', () => {
    expect(logPlace(entry(1))).toBeNull();
    expect(logPlace(entry(1, { file: 'web/board.js' }))).toBe('web/board.js');
    expect(logPlace(entry(1, { file: 'web/board.js', line: 12 }))).toBe('web/board.js:12');
    expect(logPlace(entry(1, { file: 'web/board.js', line: 12, column: 5 }))).toBe(
      'web/board.js:12:5',
    );
  });
});

describe('approving the plugins of a package', () => {
  it('names each plugin with what it brings and the rights it asks for', () => {
    expect(approvalItems([plugin('club/board'), broken], 'de')).toEqual([
      {
        name: 'club/board',
        views: ['Rundentafel', 'Split board'],
        blocks: ['Letzte Runden'],
        role: 'read',
        change: null,
      },
      { name: 'broken', views: [], blocks: [], role: null, change: null },
    ]);
  });

  it('marks what a new version asks for beyond the approval it lost', () => {
    const withdrawn = { new_plugins: ['club/sun'], more_rights: ['club/wind'] };
    const items = approvalItems(
      [plugin('club/board'), plugin('club/wind'), plugin('club/sun')],
      'en',
      withdrawn,
    );
    expect(items.map((item) => [item.name, item.change])).toEqual([
      ['club/board', null],
      ['club/wind', 'more_rights'],
      ['club/sun', 'new'],
    ]);
  });
});

describe('the offer to approve after an upload', () => {
  function extension(kinds: ExtensionPart['kind'][], changes: Partial<Extension> = {}): Extension {
    return {
      id: 'club',
      name: 'Club',
      version: '1.0.0',
      author: null,
      description: null,
      api: 1,
      size_bytes: 1,
      parts: kinds.map((kind, index) => ({ id: `club/${kind}-${index}`, kind, name: kind })),
      counts: { themes: 0, layouts: 0, certificates: 0, plugins: 0 },
      own: false,
      plugins_approved: false,
      ...changes,
    };
  }

  function api(all: Plugin[]) {
    return {
      plugins: vi.fn(async () => all),
      setExtensionApproval: vi.fn(async (_id: string, approved: boolean) => ({ approved })),
    };
  }

  const added = (extension: Extension): UploadOutcome => ({ kind: 'added', extension });
  const replaced = (extension: UploadedExtension): UploadOutcome => ({
    kind: 'replaced',
    extension,
  });

  it('asks about all plugins of the package and approves it on yes', async () => {
    const board = plugin('club/board');
    const wind = plugin('club/wind');
    const service = api([board, plugin('other/board'), wind]);
    const ask = vi.fn(async () => true);
    expect(await offerApproval(service, added(extension(['theme', 'plugin', 'plugin'])), ask)).toBe(
      'on',
    );
    expect(ask).toHaveBeenCalledWith(extension(['theme', 'plugin', 'plugin']), [board, wind], null);
    expect(service.setExtensionApproval).toHaveBeenCalledWith('club', true);
  });

  it('leaves it unapproved when the administrator says no', async () => {
    const service = api([plugin('club/board')]);
    expect(await offerApproval(service, added(extension(['plugin'])), async () => false)).toBe(
      'off',
    );
    expect(service.setExtensionApproval).not.toHaveBeenCalled();
  });

  it('asks at once when a replaced package lost its approval, naming what is new', async () => {
    const withdrawn = { new_plugins: ['club/plugin-1'], more_rights: [] };
    const uploaded = {
      ...extension(['plugin', 'plugin']),
      approval_withdrawn: withdrawn,
    };
    const service = api([plugin('club/plugin-0'), plugin('club/plugin-1')]);
    const ask = vi.fn(async () => true);
    expect(await offerApproval(service, replaced(uploaded), ask)).toBe('on');
    expect(ask).toHaveBeenCalledWith(uploaded, expect.any(Array), withdrawn);
    expect(service.setExtensionApproval).toHaveBeenCalledWith('club', true);
  });

  it('asks nothing for a package without plugins, one approved already or none usable', async () => {
    const ask = vi.fn(async () => true);
    expect(await offerApproval(api([]), added(extension(['theme'])), ask)).toBeNull();
    expect(await offerApproval(api([]), { kind: 'kept' }, ask)).toBeNull();
    const approved = extension(['plugin'], { plugins_approved: true });
    expect(await offerApproval(api([plugin('club/board')]), added(approved), ask)).toBe('already');
    const unusable = { ...broken, id: 'club/plugin-0', package: 'club' };
    expect(await offerApproval(api([unusable]), added(extension(['plugin'])), ask)).toBe(
      'unusable',
    );
    expect(ask).not.toHaveBeenCalled();
  });
});

describe('what the notice after an upload says of the plugins', () => {
  const uploaded = (changes: Partial<UploadedExtension> = {}): UploadedExtension => ({
    id: 'club',
    name: 'Club',
    version: '2.0.0',
    author: null,
    description: null,
    api: 1,
    size_bytes: 1,
    parts: [{ id: 'club/sun', kind: 'plugin', name: 'Sun' }],
    counts: { themes: 0, layouts: 0, certificates: 0, plugins: 1 },
    own: false,
    plugins_approved: false,
    ...changes,
  });
  const withdrawn = { new_plugins: ['club/sun'], more_rights: [] };

  it('says whether they run, and why they wait after a replace that asks for more', () => {
    const replaced: UploadOutcome = { kind: 'replaced', extension: uploaded() };
    expect(approvalNotice(replaced, 'on')).toBe('plugins.uploaded_on');
    expect(approvalNotice(replaced, 'already')).toBe('plugins.uploaded_on');
    expect(approvalNotice(replaced, 'off')).toBe('plugins.uploaded_off');
    const more: UploadOutcome = {
      kind: 'replaced',
      extension: uploaded({ approval_withdrawn: withdrawn }),
    };
    expect(approvalNotice(more, 'off')).toBe('plugins.uploaded_withdrawn');
    expect(approvalNotice(more, 'on')).toBe('plugins.uploaded_on');
    expect(approvalNotice(more, 'unusable')).toBe('plugins.uploaded_withdrawn');
    expect(approvalNotice(replaced, 'unusable')).toBeNull();
    expect(approvalNotice(replaced, null)).toBeNull();
    expect(approvalNotice({ kind: 'kept' }, null)).toBeNull();
    expect(t('plugins.uploaded_withdrawn')).toContain('approve');
  });
});

describe('letting a plugin run', () => {
  function service() {
    const calls: string[] = [];
    return {
      calls,
      setExtensionEnabled: vi.fn(async (id: string, enabled: boolean) => {
        calls.push(`${id} ${enabled ? 'on' : 'off'}`);
        return { enabled };
      }),
      setExtensionApproval: vi.fn(async (id: string, approved: boolean) => {
        calls.push(`${id} ${approved ? 'approved' : 'not approved'}`);
        return { approved };
      }),
    };
  }

  it('runs only while on and approved', () => {
    expect(runs(plugin('club/board'))).toBe(false);
    expect(runs(plugin('club/board', { approved: true }))).toBe(true);
    expect(runs(plugin('club/board', { approved: true, enabled: false }))).toBe(false);
  });

  it('approves its package, whose question named every plugin of it', async () => {
    const api = service();
    await letRun(api, plugin('club/board'));
    expect(api.calls).toEqual(['club approved']);
  });

  it('switches it on in a package already approved, and asks for nothing else', async () => {
    const api = service();
    await letRun(api, plugin('club/board', { approved: true, enabled: false }));
    expect(api.calls).toEqual(['club/board on']);
  });

  it('approves and switches on one that was off', async () => {
    const api = service();
    await letRun(api, plugin('club/board', { enabled: false }));
    expect(api.calls).toEqual(['club approved', 'club/board on']);
  });
});
