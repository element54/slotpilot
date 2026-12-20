// The Installed tab of the extensions page (InstalledTab.svelte): every
// package as a row (those in the data folder, then the themes built into
// SlotPilot, which are packages too and are only exported), what a package
// holds in words, its state, the tab of each of its parts, and the
// question before one is deleted, which names what goes and what in use
// goes with it (the themes and certificate design chosen, the presets that
// show a view of it), or before a part of a package made here is removed.
// See docs/development/ui.md, "The Installed tab".

import type {
  ChosenThemes,
  Extension,
  ExtensionCounts,
  ExtensionPart,
  Plugin,
  Preset,
  ThemeSummary,
} from './api';
import { areasUsing, themeName } from './extensions';
import { labelText, type Translate } from './i18n';
import type { Tab } from './menu';
import { defaultView } from './views/directory';

/** A row of the tab: a package as listed, or a theme built in as its
 * package. */
export interface InstalledRow {
  extension: Extension;
  /** Built into SlotPilot: exported, never deleted, with no size. */
  builtin: boolean;
}

/** The rows of the tab: the packages of `GET /api/extensions` in their
 * order, then the themes built in (the standard first), each as a package
 * of one theme named in the UI language. */
export function installedRows(
  extensions: readonly Extension[],
  themes: readonly ThemeSummary[],
  t: Translate,
): InstalledRow[] {
  const builtins = themes
    .filter((theme) => theme.builtin)
    .map((theme): InstalledRow => {
      const name = themeName(theme, t);
      return {
        builtin: true,
        extension: {
          id: theme.id,
          name,
          version: theme.version,
          author: null,
          description: null,
          api: null,
          size_bytes: 0,
          parts: [{ id: theme.id, kind: 'theme', name }],
          counts: { themes: 1, layouts: 0, certificates: 0, plugins: 0 },
          own: false,
          plugins_approved: false,
        },
      };
    });
  return [...extensions.map((extension) => ({ extension, builtin: false })), ...builtins];
}

/** What a row offers, in the order of its buttons. */
export type PackageAction = 'details' | 'export' | 'delete';

/** The buttons of a row: a package built in is only exported. */
export function packageActions(row: InstalledRow): PackageAction[] {
  return row.builtin ? ['details', 'export'] : ['details', 'export', 'delete'];
}

/** The kinds of parts in the order of the manifest's lists, with their
 * counts. */
const KINDS = [
  ['theme', 'themes'],
  ['layout', 'layouts'],
  ['certificate', 'certificates'],
  ['plugin', 'plugins'],
] as const satisfies readonly [ExtensionPart['kind'], keyof ExtensionCounts][];

/** `count` parts of `kind` in words: "2 themes". */
function countText(t: Translate, kind: ExtensionPart['kind'], count: number): string {
  return t(`installed.count.${kind}`, { count });
}

/** What a package holds, "2 themes, 1 layout"; "Unknown" when no part can
 * be read. */
export function contentsText(t: Translate, counts: ExtensionCounts): string {
  const parts = KINDS.filter(([, key]) => counts[key] > 0).map(([kind, key]) =>
    countText(t, kind, counts[key]),
  );
  return parts.length === 0 ? t('installed.contents_unknown') : parts.join(', ');
}

/** The tab that lists parts of `kind`. */
export function partTab(kind: ExtensionPart['kind']): Tab {
  return KINDS.find(([each]) => each === kind)?.[1] ?? 'installed';
}

/** The plugins of the package `id`, in the order given. */
export function packagePlugins<T extends Pick<Plugin, 'package'>>(
  id: string,
  plugins: readonly T[],
): T[] {
  return plugins.filter((plugin) => plugin.package === id);
}

/** What the state column says of a package: its problem, that this
 * version does not load it (one of `others`, `otherPackages`), that its
 * plugins wait for approval, or nothing. */
export type PackageStatus = 'problem' | 'not_loaded' | 'unapproved' | 'ok';

export function packageStatus(
  extension: Extension,
  others: readonly Pick<Extension, 'id'>[],
): PackageStatus {
  if (extension.problem !== undefined) return 'problem';
  if (others.some((other) => other.id === extension.id)) return 'not_loaded';
  if (extension.counts.plugins > 0 && !extension.plugins_approved) return 'unapproved';
  return 'ok';
}

/** What is in use and would go with a package: the theme chosen per area
 * and the certificate design chosen. */
export interface InUse {
  themes: ChosenThemes;
  certificate: string | null;
  /** The presets, whose view (`design`) may be one of a package. */
  presets: readonly Pick<Preset, 'name' | 'settings'>[];
}

/** The names of the presets, in their order, that show a view of `parts`:
 * a layout (`<package>/<part>`) or a plugin's view (its id, or with the
 * view's name after a dot). Once the part is gone they show the standard
 * view, as for any view not known (`resolvePending`). */
export function presetsUsing(parts: readonly ExtensionPart[], presets: InUse['presets']): string[] {
  const ids = parts
    .filter((part) => part.kind === 'layout' || part.kind === 'plugin')
    .map((part) => part.id);
  return presets
    .filter(({ settings }) => {
      const design = settings.design;
      return (
        typeof design === 'string' && ids.some((id) => design === id || design.startsWith(`${id}.`))
      );
    })
    .map((preset) => preset.name);
}

/** The line below the question before `extension` is deleted: what it
 * removes, by kind with the names, then each theme an area uses, the
 * certificate design chosen and the presets that show a view of it, which
 * fall back to the standard, Classic and the standard view. */
export function deleteDetail(t: Translate, extension: Extension, inUse: InUse): string {
  const { parts } = extension;
  const removed = KINDS.flatMap(([kind]) => {
    const names = parts.filter((part) => part.kind === kind).map((part) => part.name);
    return names.length === 0 ? [] : [`${countText(t, kind, names.length)} (${names.join(', ')})`];
  });
  const lines = [
    removed.length === 0
      ? t('installed.delete_folder')
      : t('installed.delete_parts', { parts: removed.join(', ') }),
    ...usedLines(t, parts, inUse),
  ];
  return lines.join(' ');
}

/** What in use goes with `parts`: each theme an area uses, the
 * certificate design chosen and the presets that show a view of them,
 * which fall back to the standard, Classic and the standard view. */
function usedLines(t: Translate, parts: readonly ExtensionPart[], inUse: InUse): string[] {
  const lines: string[] = [];
  for (const part of parts.filter((part) => part.kind === 'theme')) {
    const used = areasUsing(part.id, inUse.themes);
    if (used.length === 0) continue;
    const which = used.length > 1 ? 'both' : used[0];
    lines.push(t(`installed.delete_used.${which}`, { name: part.name }));
  }
  const design = parts.find((part) => part.kind === 'certificate' && part.id === inUse.certificate);
  if (design !== undefined) {
    lines.push(
      t('installed.delete_chosen', {
        name: design.name,
        classic: t('certificates.design.classic'),
      }),
    );
  }
  const presets = presetsUsing(parts, inUse.presets);
  if (presets.length > 0) {
    // A view built in, named by its key: the language matters for none.
    const view = labelText(defaultView().names.title, t, '');
    lines.push(
      presets.length === 1
        ? t('installed.delete_preset', { name: presets[0], view })
        : t('installed.delete_presets', {
            names: presets.map((name) => t('installed.preset_name', { name })).join(', '),
            view,
          }),
    );
  }
  return lines;
}

/** Whether the parts of the row's package are removed one by one in its
 * details: a package made here (with an editor), without a problem. */
export function mayRemoveParts(row: InstalledRow): boolean {
  return !row.builtin && row.extension.own && row.extension.problem === undefined;
}

/** The question before the part `part` of `extension` is removed, and
 * whether the whole package goes with it: the last part asks whether the
 * package is deleted, naming what goes as `deleteDetail` does; another
 * names the part, that its files go, and what in use goes with it. */
export interface RemovePartQuestion {
  text: string;
  detail: string;
  confirm: string;
  danger: true;
  deletePackage: boolean;
}

export function removePartQuestion(
  t: Translate,
  extension: Extension,
  part: ExtensionPart,
  inUse: InUse,
): RemovePartQuestion {
  const pkg = extension.name ?? extension.id;
  if (extension.parts.length <= 1) {
    return {
      text: t('installed.remove_last', { name: part.name, package: pkg }),
      detail: deleteDetail(t, extension, inUse),
      confirm: t('action.delete'),
      danger: true,
      deletePackage: true,
    };
  }
  return {
    text: t('installed.remove_question', { name: part.name, package: pkg }),
    detail: [t('installed.remove_files'), ...usedLines(t, [part], inUse)].join(' '),
    confirm: t('installed.remove'),
    danger: true,
    deletePackage: false,
  };
}
