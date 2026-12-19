// The frame's side of the block interface (blockApi.ts): a `BlockContext`
// per block of a layout gives it what belongs to its field (the area, the
// unit of the design pixels, its own settings in the layout, its plugin and
// that plugin's data, and to a block built in the image the layout gives it and the
// commands its entry gives, `blockCommands`) and hands on all else of the
// view's `ViewContext` as it is, without a copy: the snapshot, the log,
// the lanes, the look and the texts are the view's own. Its `subscribe` watches the view's sources and its own
// in one watch. See docs/development/views.md,
// "Blocks".

import type { Role } from '../api';
import type { FormDescription, FormValues } from '../form/described';
import type { Translate } from '../i18n';
import type { Snapshot, Status } from '../protocol';
import type { BlockCommandKind } from './blockEntries';
import type { ViewEntry } from './directory';
import type { GhostSetup } from './ghost';
import { blockOptions } from './options';
import type { SpeedMode } from './speed';
import type {
  ViewAnnouncement,
  ViewArea,
  ViewFormat,
  ViewId,
  ViewLanes,
  ViewLogEntry,
  ViewLook,
  ViewPlugin,
  ViewReplay,
  ViewSource,
} from './viewApi';
import {
  blockCommands,
  effectWatch,
  Subscribers,
  type BuiltinBlockApi,
  type BuiltinCommands,
  type BuiltinViewApi,
  type Watch,
} from './viewContext.svelte';

/** Where a `BlockContext` reads what belongs to its block's field:
 * functions of the layout, each read anew at every access. */
export interface BlockSources {
  /** The area of the field, in CSS pixels. */
  area: () => ViewArea;
  /** The CSS pixels of one design pixel. */
  unit: () => number;
  /** The description of the entry's own settings. */
  settings: () => FormDescription;
  /** Its own settings as the layout gives them, unchecked. */
  options: () => Readonly<Record<string, unknown>>;
  /** The plugin it is of; none unless given (a block built in). */
  plugin?: () => ViewPlugin | null;
  /** What the service part of its plugin published last; none unless
   * given. */
  pluginData?: () => unknown;
  /** Where the image the layout gives it is served; none unless given. */
  image?: () => string | null;
  /** The commands its entry says it gives (`BlockEntry.commands`); none
   * unless given. */
  commands?: () => BlockCommandKind;
  /** Where the layout has race control's buttons (`controls` of what the
   * layout can do); over it unless given. */
  controls?: () => ViewEntry['controls'];
}

/** What the frame gives one block of a layout. */
export class BlockContext implements BuiltinBlockApi {
  readonly lanes: ViewLanes;
  readonly look: ViewLook;
  readonly format: ViewFormat;
  readonly commands: BuiltinCommands;

  #view: BuiltinViewApi;
  #sources: BlockSources;
  #options: FormValues;
  #subscribers: Subscribers;

  constructor(view: BuiltinViewApi, sources: BlockSources, watch: Watch = effectWatch) {
    this.#view = view;
    this.#sources = sources;
    this.#options = $derived(blockOptions(sources.settings(), sources.options()));
    this.#subscribers = new Subscribers(watch, () => this.#track());
    this.lanes = view.lanes;
    this.look = view.look;
    this.format = view.format;
    this.commands = blockCommands(
      view.commands,
      () => sources.commands?.() ?? 'none',
      () => sources.controls?.() ?? 'overlay',
    );
  }

  get area(): ViewArea {
    return this.#sources.area();
  }

  get unit(): number {
    return this.#sources.unit();
  }

  get options(): Readonly<FormValues> {
    return this.#options;
  }

  get plugin(): ViewPlugin | null {
    return this.#sources.plugin?.() ?? null;
  }

  get pluginData(): unknown {
    return this.#sources.pluginData?.() ?? null;
  }

  get image(): string | null {
    return this.#sources.image?.() ?? null;
  }

  get api(): number {
    return this.#view.api;
  }

  get id(): ViewId {
    return this.#view.id;
  }

  get snapshot(): Snapshot {
    return this.#view.snapshot;
  }

  get status(): Status | null {
    return this.#view.status;
  }

  get source(): ViewSource {
    return this.#view.source;
  }

  get replay(): ViewReplay | null {
    return this.#view.replay;
  }

  get preview(): boolean {
    return this.#view.preview;
  }

  get connected(): boolean {
    return this.#view.connected;
  }

  get log(): readonly ViewLogEntry[] {
    return this.#view.log;
  }

  get speed(): SpeedMode {
    return this.#view.speed;
  }

  get ghost(): GhostSetup | null {
    return this.#view.ghost;
  }

  get t(): Translate {
    return this.#view.t;
  }

  get login(): Role | null {
    return this.#view.login;
  }

  has(feature: string): boolean {
    return this.#view.has(feature);
  }

  /** Reads the view's sources and the block's own, for the watch of
   * `subscribe`. */
  #track(): void {
    this.#view.track();
    const sources = this.#sources;
    const area = sources.area();
    void area.width;
    void area.height;
    sources.unit();
    sources.settings();
    sources.options();
    sources.plugin?.();
    sources.pluginData?.();
    sources.image?.();
    sources.commands?.();
    sources.controls?.();
  }

  subscribe(listener: () => void): () => void {
    return this.#subscribers.subscribe(listener);
  }

  onAnnouncement(listener: (announcement: ViewAnnouncement) => void): () => void {
    return this.#view.onAnnouncement(listener);
  }
}
