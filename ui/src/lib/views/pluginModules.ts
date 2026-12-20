// The modules of the views and blocks of plugins: loaded from the service
// by `import()` when a view or block is first shown, at the address of
// the plugin's files by its checksum (`/api/extensions/<id>/v/<checksum>/`,
// so the content security policy of the pages lets them in as the
// service's own), at most `PLUGIN_LOAD_DEADLINE_MS`, once per address.
// A plugin's module gets only the published interface (`publishedView`,
// `publishedBlock`), never what the views and blocks built in get besides
// (texts, commands). That is no boundary: the module runs in the page's
// own window, with the login of whoever looks at it (docs/development/
// views.md, "One window, no isolation"). What goes wrong (a module that does not
// load, has no `mount`, or throws when it mounts or unmounts) goes into
// the plugin's log on the service, with its file and line, when an
// administrator is logged in on the page, once per page; the frame shows
// the view as failed, or leaves the block's field empty. See
// docs/development/views.md, "Views and blocks of plugins".

import { Api, type PluginLogReport, type Role } from '../api';
import type { BlockApi } from './blockApi';
import { blockEntry, type BlockType } from './blockEntries';
import type { DeferredModule, ViewModuleOf } from './host';
import type { ViewApi, ViewHandle, ViewModule, ViewPlugin } from './viewApi';
import type { BuiltinBlockApi, BuiltinViewApi } from './viewContext.svelte';

/** How long a module of a plugin may take to load before it counts as
 * failed. */
export const PLUGIN_LOAD_DEADLINE_MS = 5000;

/** A module of a plugin's view or block and where it is served. */
export interface PluginModuleSource {
  /** The plugin it is of, as its view or block is given it. */
  plugin: ViewPlugin;
  /** Where the plugin's files are served, ending with `/`
   * (`ViewPlugin.base` of `GET /api/views`). */
  base: string;
  /** The module's path in the package (`web/board.js`). */
  module: string;
}

/** Imports the module at an address. */
export type Importer = (url: string) => Promise<unknown>;
/** Writes a report into the log of the plugin `id`. */
export type Reporter = (id: string, report: PluginLogReport) => Promise<void>;

/** The browser's own `import()`, which Vite leaves as it is. */
const browserImport: Importer = (url) => import(/* @vite-ignore */ url);

/** The fields of the view interface, handed on as getters. */
const viewFields = [
  'api',
  'id',
  'snapshot',
  'status',
  'source',
  'replay',
  'preview',
  'connected',
  'area',
  'lanes',
  'log',
  'look',
  'speed',
  'ghost',
  'options',
  'plugin',
  'format',
] as const satisfies readonly (keyof ViewApi)[];
/** The functions of the view interface, handed on bound. */
const viewMethods = [
  'has',
  'subscribe',
  'onAnnouncement',
] as const satisfies readonly (keyof ViewApi)[];
/** The fields a block has besides the view's. */
const blockFields = ['unit', 'pluginData'] as const satisfies readonly (keyof BlockApi)[];

// Fails to compile when the interface has a member not listed above.
type UnlistedOfView = Exclude<
  keyof ViewApi,
  (typeof viewFields)[number] | (typeof viewMethods)[number]
>;
type UnlistedOfBlock = Exclude<keyof BlockApi, keyof ViewApi | (typeof blockFields)[number]>;
const allListed: [UnlistedOfView | UnlistedOfBlock] extends [never]
  ? true
  : UnlistedOfView | UnlistedOfBlock = true;
void allListed;

/** An object of `inner`'s `fields`, each read from it at every access, and
 * its `methods`, bound to it: nothing else of it. */
function published<T extends object>(
  inner: T,
  fields: readonly (keyof T)[],
  methods: readonly (keyof T)[],
): T {
  const shown = {} as T;
  for (const key of fields) {
    Object.defineProperty(shown, key, { get: () => inner[key], enumerable: true });
  }
  for (const key of methods) {
    const method = inner[key] as (...args: unknown[]) => unknown;
    Object.defineProperty(shown, key, {
      value: (...args: unknown[]) => method.apply(inner, args),
      enumerable: true,
    });
  }
  return Object.freeze(shown);
}

/** The view interface of `view` and nothing else: what a plugin's view
 * gets of the frame's `ViewContext`. */
export function publishedView(view: ViewApi): ViewApi {
  return published(view, viewFields, viewMethods);
}

/** The block interface of `block` and nothing else: what a plugin's block
 * gets of its `BlockContext`. */
export function publishedBlock(block: BlockApi): BlockApi {
  return published(block, [...viewFields, ...blockFields], viewMethods);
}

/** The module a module's namespace stands for: its export `mount`, or a
 * default export with `mount`. */
function moduleOf(namespace: unknown, path: string): ViewModule {
  const exports = namespace as { mount?: unknown; default?: { mount?: unknown } } | null;
  if (typeof exports?.mount === 'function') {
    const mount = exports.mount as ViewModule['mount'];
    return { mount: (target, view) => mount(target, view) };
  }
  const fallback = exports?.default;
  if (typeof fallback?.mount === 'function') {
    return { mount: (target, view) => (fallback as ViewModule).mount(target, view) };
  }
  throw new TypeError(`${path} exports no function mount`);
}

/** What is wrong, as a line of the log: the error's name and message. */
function describe(error: unknown): string {
  if (error instanceof Error) return `${error.name}: ${error.message}`;
  return String(error);
}

/** Where in the plugin's files at `base` `error` happened, by its stack:
 * the first place of the stack in them, the file as its path in the
 * package; else `module` without a line. */
export function placeOf(
  error: unknown,
  base: string,
  module: string,
): Pick<PluginLogReport, 'file' | 'line' | 'column'> {
  const stack = error instanceof Error ? (error.stack ?? '') : '';
  const escaped = base.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const found = new RegExp(`${escaped}([^\\s()?#]+?):(\\d+):(\\d+)`).exec(stack);
  if (found === null) return { file: module };
  return { file: found[1], line: Number(found[2]), column: Number(found[3]) };
}

/** The modules of plugins a page loads, once per address. */
export class PluginModules {
  #import: Importer;
  #report: Reporter;
  #deadline: number;
  #loading = new Map<string, Promise<ViewModule>>();
  #views = new Map<string, DeferredModule<BuiltinViewApi>>();
  #blocks = new Map<string, DeferredModule<BuiltinBlockApi>>();
  #reported = new Set<string>();

  constructor(
    importer: Importer = browserImport,
    report: Reporter = (id, report) => new Api().reportPluginError(id, report),
    deadline = PLUGIN_LOAD_DEADLINE_MS,
  ) {
    this.#import = importer;
    this.#report = report;
    this.#deadline = deadline;
  }

  /** The module at `base` + `path`, loaded once; one that failed is
   * loaded anew when asked again. It fails when the import fails, takes
   * longer than the deadline, or exports no `mount`. */
  load(base: string, path: string): Promise<ViewModule> {
    const url = base + path;
    const known = this.#loading.get(url);
    if (known !== undefined) return known;
    const loading = new Promise<ViewModule>((resolve, reject) => {
      const timer = setTimeout(
        () => reject(new Error(`${path} did not load within ${this.#deadline / 1000} s`)),
        this.#deadline,
      );
      let imported: Promise<unknown>;
      try {
        imported = this.#import(url);
      } catch (error) {
        imported = Promise.reject(error);
      }
      imported.then(
        (namespace) => {
          clearTimeout(timer);
          try {
            resolve(moduleOf(namespace, path));
          } catch (error) {
            reject(error);
          }
        },
        (error: unknown) => {
          clearTimeout(timer);
          reject(error);
        },
      );
    });
    this.#loading.set(url, loading);
    loading.catch(() => {
      if (this.#loading.get(url) === loading) this.#loading.delete(url);
    });
    return loading;
  }

  /** The module of a plugin's view as the frame hosts it, the same for
   * the same source: loaded when first shown, mounted with the published
   * interface only. */
  view(source: PluginModuleSource): DeferredModule<BuiltinViewApi> {
    return this.#deferred(this.#views, source, publishedView);
  }

  /** The module of a plugin's block as its field hosts it, as `view`. */
  block(source: PluginModuleSource): DeferredModule<BuiltinBlockApi> {
    return this.#deferred(this.#blocks, source, publishedBlock);
  }

  #deferred<V extends BuiltinViewApi | BuiltinBlockApi, P extends ViewApi>(
    known: Map<string, DeferredModule<V>>,
    source: PluginModuleSource,
    publish: (view: V) => P,
  ): DeferredModule<V> {
    const key = `${source.plugin.id}\n${source.base}${source.module}`;
    let deferred = known.get(key);
    if (deferred === undefined) {
      deferred = {
        load: (view) =>
          this.load(source.base, source.module).then(
            (loaded) => this.#guarded(loaded, source, publish),
            (error: unknown) => {
              this.#tell(source, view, 'load', error);
              throw error;
            },
          ),
      };
      known.set(key, deferred);
    }
    return deferred;
  }

  /** `loaded` as the frame mounts it: with the published interface, and
   * what it throws told to the plugin's log. */
  #guarded<V extends BuiltinViewApi | BuiltinBlockApi, P extends ViewApi>(
    loaded: ViewModule,
    source: PluginModuleSource,
    publish: (view: V) => P,
  ): ViewModuleOf<V> {
    return {
      mount: (target, view) => {
        let handle: ViewHandle;
        try {
          handle = loaded.mount(target, publish(view) as unknown as ViewApi);
          if (typeof handle?.unmount !== 'function') {
            throw new TypeError(`mount of ${source.module} returned no handle with unmount`);
          }
        } catch (error) {
          this.#tell(source, view, 'mount', error);
          throw error;
        }
        return {
          unmount: () => {
            try {
              handle.unmount();
            } catch (error) {
              this.#tell(source, view, 'unmount', error);
              throw error;
            }
          },
        };
      },
    };
  }

  /** Writes what went wrong into the plugin's log, when an administrator
   * is logged in (never in a preview), once per page for the same
   * error. */
  #tell(
    source: PluginModuleSource,
    view: { login: Role | null; preview: boolean },
    phase: 'load' | 'mount' | 'unmount',
    error: unknown,
  ): void {
    if (view.login !== 'admin' || view.preview) return;
    const place = placeOf(error, source.base, source.module);
    const text = `${source.module}: ${phase} failed: ${describe(error)}`;
    const key = [source.plugin.id, text, place.file, place.line, place.column].join('\n');
    if (this.#reported.has(key)) return;
    this.#reported.add(key);
    this.#report(source.plugin.id, { level: 'error', text, ...place }).catch(() => {});
  }
}

/** The modules of plugins of this page. */
export const pluginModules = new PluginModules();

/** The module of the plugin's block of `type`, as its field hosts it;
 * `null` for a type no plugin of the directory has. */
export function pluginBlockModule(
  type: BlockType,
  modules: PluginModules = pluginModules,
): DeferredModule<BuiltinBlockApi> | null {
  const source = blockEntry(type)?.source;
  return source === undefined ? null : modules.block(source);
}
