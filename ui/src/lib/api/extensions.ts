// Extension packages, their parts, and plugins.

import type { Schemas } from './schemas';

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
