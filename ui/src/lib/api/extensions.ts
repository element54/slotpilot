// Extension packages, their parts, and plugins.

import type { Schemas } from './schemas';
import { SeriesApi } from './series';

/** Whether a part of an extension package is on. */
export type ExtensionEnabled = Schemas['ExtensionEnabled'];
/** Whether the plugins of an extension package are approved to run. */
export type ExtensionApproval = Schemas['ExtensionApproval'];
/** A plugin as administrators see it: whether it is on, whether its
 * package's plugins are approved (it runs only with both), the checksum
 * of its package's files, what its manifest carries (`plugin`, every default filled
 * in; `null` with a `problem`) and the values of its settings an
 * administrator gave (`settings`; a field without one has its default).
 * The forms in it have the shape of `FormDescription` in
 * `form/described.ts`. */
export type Plugin = Schemas['Plugin'];
/** A race view of a plugin, with its `id` among the race views. */
export type PluginViewEntry = Schemas['PluginViewEntry'];
/** A block of a plugin, with its `type` as a layout names it. */
export type PluginBlockEntry = Schemas['PluginBlockEntry'];
/** A plugin as displays get it in `ViewPackages.plugins`: its views and
 * blocks, where its files are served (`base`, by the checksum of its
 * code) and the values of its settings in effect. */
export type ViewPlugin = Schemas['ViewPlugin'];
/** The rights a plugin asks for: `read` in this version. */
export type PluginRole = Schemas['PluginRole'];
/** The values of a plugin's settings by key. */
export type PluginSettingValues = Schemas['PluginSettingValues'];
/** An entry of a plugin's log. */
export type PluginLogEntry = Schemas['PluginLogEntry'];
/** What went wrong with a plugin in a browser, for its log. */
export type PluginLogReport = Schemas['PluginLogReport'];

/** The extension packages in the data folder, with the version of the
 * extension interface this SlotPilot loads. */
export type ExtensionList = Schemas['ExtensionList'];
/** An extension package with its parts (`parts`, each with its id
 * `<package>/<part>`, kind and name, and `counts` per kind), whether an
 * editor made it (`own`), whether its plugins are approved, and `problem`
 * if it is not loaded. */
export type Extension = Schemas['Extension'];
/** A package as an upload took it: with `approval_withdrawn` if it
 * replaced one whose plugins were approved and asks for more (a new
 * plugin, more rights), so that its plugins wait for a new approval. */
export type UploadedExtension = Schemas['UploadedExtension'];
/** What a replaced package asks for beyond the approval it lost: its new
 * plugins and those asking for more rights, by their ids. */
export type ApprovalWithdrawn = Schemas['ApprovalWithdrawn'];
/** Where a part made with an editor goes: a new package (`name`), or a
 * package made with an editor (`id`); neither is a new package named as
 * the part. */
export type PackageTarget = Schemas['PackageTarget'];
export type RemovedPart = Schemas['RemovedPart'];
/** A part of a package: a theme, layout, certificate design or plugin. */
export type ExtensionPart = Schemas['ExtensionPart'];
/** How many parts of each kind a package holds. */
export type ExtensionCounts = Schemas['ExtensionCounts'];
export type ExtensionProblem = Schemas['ExtensionProblem'];

/** The id of a part as two segments of an address: `<package>/<part>`,
 * each encoded. A built-in theme's id (`standard`, `slotpilot-neon`) is
 * one segment. */
export function partPath(id: string): string {
  return id.split('/').map(encodeURIComponent).join('/');
}

/** Where administrators download the package `id` as a ZIP archive (also
 * a built-in theme, and `standard` as a template). */
export function extensionExportUrl(id: string): string {
  return `/api/extensions/${encodeURIComponent(id)}/export.zip`;
}

/** Where anyone reads the file `path` (e.g. `images/logo.svg`) of the
 * package `id`; `version` makes the address change with the file. */
export function extensionFileUrl(id: string, path: string, version?: string): string {
  const parts = path.split('/').map(encodeURIComponent).join('/');
  const url = `/api/extensions/${encodeURIComponent(id)}/files/${parts}`;
  return version === undefined ? url : `${url}?v=${encodeURIComponent(version)}`;
}

export class ExtensionsApi extends SeriesApi {
  /** The extension packages in the data folder (administrators). */
  extensions(): Promise<ExtensionList> {
    return this.request('GET', '/api/extensions');
  }

  /** Uploads the package in the ZIP archive `file` (administrators); a
   * package with the same id is refused with `extension_exists` unless
   * `replace`. A package replaced keeps its plugins' approval unless it
   * asks for more (`approval_withdrawn`). */
  uploadExtension(file: Blob, replace = false): Promise<UploadedExtension> {
    const query = replace ? '?replace=true' : '';
    return this.send('POST', `/api/extensions${query}`, {
      headers: { 'Content-Type': 'application/zip' },
      body: file,
    });
  }

  /** Deletes the package `id` with all its parts (administrators); a
   * built-in theme is refused with `builtin_theme`. */
  deleteExtension(id: string): Promise<void> {
    return this.request('DELETE', `/api/extensions/${encodeURIComponent(id)}`);
  }

  /** Removes the part `id` (`<package>/<part>`) of a package made with an
   * editor (administrators), with the files only it names; the last part
   * of a package is refused with `extension_last_part` unless
   * `deletePackage` lets the whole package go. */
  removeExtensionPart(id: string, deletePackage = false): Promise<RemovedPart> {
    const [pkg = '', part = ''] = id.split('/');
    const query = deletePackage ? '?delete_package=true' : '';
    return this.request(
      'DELETE',
      `/api/extensions/${encodeURIComponent(pkg)}/parts/${encodeURIComponent(part)}${query}`,
    );
  }

  /** Switches the part `id` (`<package>/<part>`) off or on
   * (administrators); only a layout or a plugin can be switched
   * (`extension_not_switchable` otherwise). A plugin runs only while its
   * package's plugins are approved too (`setExtensionApproval`). */
  setExtensionEnabled(id: string, enabled: boolean): Promise<ExtensionEnabled> {
    const body: ExtensionEnabled = { enabled };
    const [pkg = '', part = ''] = id.split('/');
    return this.request(
      'PUT',
      `/api/extensions/${encodeURIComponent(pkg)}/parts/${encodeURIComponent(part)}/enabled`,
      body,
    );
  }

  /** Approves the plugins of the package `id` or takes that back
   * (administrators; `extension_not_switchable` for a package without
   * plugins). Approving lets the code of all its plugins run on the
   * displays: ask first. */
  setExtensionApproval(id: string, approved: boolean): Promise<ExtensionApproval> {
    const body: ExtensionApproval = { approved };
    return this.request('PUT', `/api/extensions/${encodeURIComponent(id)}/approval`, body);
  }

  /** The plugins (administrators), sorted by id, those that are off or
   * have a problem too. */
  plugins(): Promise<Plugin[]> {
    return this.request('GET', '/api/plugins');
  }

  /** The plugin `id` (administrators); `unknown_plugin` if there is
   * none. */
  plugin(id: string): Promise<Plugin> {
    return this.request('GET', `/api/plugins/${partPath(id)}`);
  }

  /** Replaces the values of the settings of the plugin `id`
   * (administrators), all at once; one left out has its default.
   * `plugin_settings_invalid` with `details.field` the key and
   * `details.reason` a code of `form.problem.<code>` (or `wrong_type`,
   * `unknown_key`) for a value not taken, `plugin_unusable` for a plugin
   * with a problem. */
  setPluginSettings(id: string, values: PluginSettingValues): Promise<Plugin> {
    return this.request('PUT', `/api/plugins/${partPath(id)}/settings`, values);
  }

  /** The log of the plugin `id` (administrators), oldest first: only the
   * entries after the number `after` if given. */
  pluginLog(id: string, after?: number): Promise<PluginLogEntry[]> {
    const query = after === undefined ? '' : `?after=${after}`;
    return this.request<{ entries: PluginLogEntry[] }>(
      'GET',
      `/api/plugins/${partPath(id)}/log${query}`,
    ).then((log) => log.entries);
  }

  /** Writes what went wrong with the plugin `id` in this browser into its
   * log; only with an administrator's login. */
  reportPluginError(id: string, report: PluginLogReport): Promise<void> {
    return this.request('POST', `/api/plugins/${partPath(id)}/log`, report);
  }
}
