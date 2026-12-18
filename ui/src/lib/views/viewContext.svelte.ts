// The frame's side of the view interface (viewApi.ts): `ViewContext`
// gives a race view what the frame (ViewPage.svelte) holds, read through
// the frame's own source functions at each access, without copies: the
// snapshot of each tick is handed on as it is. Svelte views read its
// fields in their templates and follow them like any state; other views
// hear of changes through `subscribe`, which watches the sources in an
// effect only while someone listens. The frame hands on the race events it
// hears (`announce`), and a built-in view gets what is never published
// (`BuiltinViewApi`). See docs/development/views.md.

import { untrack } from 'svelte';
import { designValue } from '../designValues';
import {
  allFields,
  defaultValues,
  fieldProblem,
  type FieldValue,
  type FormDescription,
  type FormValues,
} from '../form/described';
import type { Language, Translate } from '../i18n';
import type { Snapshot, Status } from '../protocol';
import type { GhostSetup } from './ghost';
import type { SpeedMode } from './speed';
import {
  VIEW_API,
  type ViewAnnouncement,
  type ViewApi,
  type ViewArea,
  type ViewId,
  type ViewLanes,
  type ViewLogEntry,
  type ViewLook,
  type ViewSource,
} from './viewApi';

/** What a built-in view gets besides the interface; never published. */
export interface BuiltinViewApi extends ViewApi {
  /** The texts of SlotPilot in the view's language. */
  readonly t: Translate;
}

/** Where a `ViewContext` reads what it gives: functions of the frame,
 * each read anew at every access. */
export interface ViewSources {
  id: () => ViewId;
  /** Read only while a view is mounted, which the frame does only with a
   * snapshot. */
  snapshot: () => Snapshot;
  status: () => Status | null;
  source: () => ViewSource;
  preview: () => boolean;
  connected: () => boolean;
  area: () => ViewArea;
  lanes: () => readonly number[];
  canChoose: () => boolean;
  /** Opens the frame's lane choice. */
  chooseLanes: () => void;
  log: () => readonly ViewLogEntry[];
  scheme: () => 'light' | 'dark';
  language: () => Language;
  revision: () => string;
  logo: () => string | null;
  trackLogo: () => string | null;
  speed: () => SpeedMode;
  ghost: () => GhostSetup | null;
  /** The description of the entry's own settings. */
  settings: () => FormDescription;
  /** Its own settings as the link or preset gives them, unchecked. */
  options: () => Readonly<Record<string, string>>;
  t: Translate;
  /** The value of a custom property (`--<name>`) as computed now; by
   * default on the page's `<html>`. */
  computed?: (property: string) => string;
}

/** Watches what `read` reads and calls `changed` after each change of it,
 * until the function it returns is called. */
export type Watch = (read: () => void, changed: () => void) => () => void;

/** A `Watch` by a Svelte effect of its own, outside any component. */
export const effectWatch: Watch = (read, changed) => {
  let first = true;
  return $effect.root(() => {
    $effect(() => {
      read();
      if (first) {
        first = false;
        return;
      }
      untrack(changed);
    });
  });
};

const pageComputed = (property: string) =>
  getComputedStyle(document.documentElement).getPropertyValue(property);

/** Calls each of `listeners` with `call`; one that fails is written to the
 * console and does not keep the others from it. */
function callEach<L>(listeners: Iterable<L>, call: (listener: L) => void): void {
  for (const listener of [...listeners]) {
    try {
      call(listener);
    } catch (error) {
      console.error('A race view failed to take a change:', error);
    }
  }
}

/** A raw option (as a link gives it) as a value of `type`; `undefined` for
 * none. */
function rawValue(type: string, raw: string | undefined): FieldValue | undefined {
  if (raw === undefined || raw === '') return undefined;
  if (type !== 'number') return raw;
  const number = Number(raw);
  return Number.isFinite(number) ? number : undefined;
}

/**
 * The own settings of a view: for each field its value as given in `raw`
 * where that is valid for the field, else its default; what the
 * description does not name is left out. Only texts, numbers, choices and
 * colours can be given.
 */
export function viewOptions(
  description: FormDescription,
  raw: Readonly<Record<string, string>>,
): FormValues {
  const values = defaultValues(description);
  for (const field of allFields(description)) {
    if (!['text', 'number', 'choice', 'color'].includes(field.type)) continue;
    if (!Object.hasOwn(raw, field.key)) continue;
    const value = rawValue(field.type, raw[field.key]);
    if (value !== undefined && fieldProblem(field, value) === null) values[field.key] = value;
  }
  return values;
}

/** What the frame gives a race view, read from its sources. */
export class ViewContext implements BuiltinViewApi {
  readonly api = VIEW_API;
  readonly lanes: ViewLanes;
  readonly look: ViewLook;

  #sources: ViewSources;
  #watch: Watch;
  #options: FormValues;
  #listeners = new Set<() => void>();
  #stopWatching: (() => void) | null = null;
  #heard = new Set<(announcement: ViewAnnouncement) => void>();

  constructor(sources: ViewSources, watch: Watch = effectWatch) {
    this.#sources = sources;
    this.#watch = watch;
    this.#options = $derived(viewOptions(sources.settings(), sources.options()));
    const computed = sources.computed ?? pageComputed;
    this.lanes = {
      get shown() {
        return sources.lanes();
      },
      get canChoose() {
        return sources.canChoose();
      },
      choose: () => sources.chooseLanes(),
    };
    this.look = {
      get scheme() {
        return sources.scheme();
      },
      get language() {
        return sources.language();
      },
      get revision() {
        return sources.revision();
      },
      value(name: string) {
        if (designValue(name)?.public !== true) return null;
        const value = computed(`--${name}`).trim();
        return value === '' ? null : value;
      },
      get logo() {
        return sources.logo();
      },
      get trackLogo() {
        return sources.trackLogo();
      },
    };
  }

  get id(): ViewId {
    return this.#sources.id();
  }

  get snapshot(): Snapshot {
    return this.#sources.snapshot();
  }

  get status(): Status | null {
    return this.#sources.status();
  }

  get source(): ViewSource {
    return this.#sources.source();
  }

  get preview(): boolean {
    return this.#sources.preview();
  }

  get connected(): boolean {
    return this.#sources.connected();
  }

  get area(): ViewArea {
    return this.#sources.area();
  }

  get log(): readonly ViewLogEntry[] {
    return this.#sources.log();
  }

  get speed(): SpeedMode {
    return this.#sources.speed();
  }

  get ghost(): GhostSetup | null {
    return this.#sources.ghost();
  }

  get options(): Readonly<FormValues> {
    return this.#options;
  }

  get t(): Translate {
    return this.#sources.t;
  }

  /** Reads every source, for the watch of `subscribe`. */
  #readAll(): void {
    const sources = this.#sources;
    sources.id();
    sources.snapshot();
    sources.status();
    sources.source();
    sources.preview();
    sources.connected();
    const area = sources.area();
    void area.width;
    void area.height;
    sources.lanes();
    sources.canChoose();
    sources.log();
    sources.scheme();
    sources.language();
    sources.revision();
    sources.logo();
    sources.trackLogo();
    sources.speed();
    sources.ghost();
    sources.settings();
    sources.options();
  }

  subscribe(listener: () => void): () => void {
    // A listener of its own, so that the same function twice is two.
    const own = () => listener();
    this.#listeners.add(own);
    if (this.#stopWatching === null) {
      this.#stopWatching = this.#watch(
        () => this.#readAll(),
        () => callEach(this.#listeners, (each) => each()),
      );
    }
    return () => {
      if (!this.#listeners.delete(own) || this.#listeners.size > 0) return;
      this.#stopWatching?.();
      this.#stopWatching = null;
    };
  }

  onAnnouncement(listener: (announcement: ViewAnnouncement) => void): () => void {
    const own = (announcement: ViewAnnouncement) => listener(announcement);
    this.#heard.add(own);
    return () => void this.#heard.delete(own);
  }

  /** Hands the race events the frame heard (`HeardEvents.heard`) to the
   * view's listeners, in order. */
  announce(announcements: readonly ViewAnnouncement[]): void {
    for (const announcement of announcements) {
      callEach(this.#heard, (listener) => listener(announcement));
    }
  }
}
