// The interface a race view is given: what the frame around it
// (ViewPage.svelte) tells it, and the contract by which the frame shows it
// in an element and takes it away again. Plain TypeScript without Svelte,
// texts or commands, so that it can later be published as it is for views
// of packages: only types and the version, which a guard test holds to.
// The frame's side is `ViewContext` (viewContext.svelte.ts); see
// docs/development/views.md.

import { extensionApi } from '../designValues';
import type { FormValues } from '../form/described';
import type { Language } from '../i18n';
import type { Announcement, Snapshot, Status } from '../protocol';
import type { GhostSetup } from './ghost';
import type { SpeedMode } from './speed';

/** The id of a view: a built-in's, later a package's. */
export type ViewId = string;

/** The version of the view interface: the one version of the extension
 * interface, which a package names as its `api`. */
export const VIEW_API: number = extensionApi;

/**
 * A view as a module: what a built-in view is through its adapter and what
 * a package's view will export.
 *
 * The frame mounts a view only once it has a snapshot, and unmounts it when
 * one of its own screens covers it or another view is chosen; it may mount
 * it again at any time. Should `mount` or `unmount` throw, the frame
 * catches it, writes it to the console and shows that the view cannot be
 * shown in its place; the frame itself goes on, and the next mount is
 * tried after a failed unmount all the same.
 */
export interface ViewModule {
  /** Shows the view in `target`, which the frame owns; the frame may
   * unmount and mount it again at any time (another view, a screen
   * covering it). */
  mount(target: HTMLElement, view: ViewApi): ViewHandle;
}

/** A mounted view. `unmount` takes away all it added to its target and
 * ends what it started: timers, and the listeners it gave `subscribe`
 * and `onAnnouncement`, by the functions these returned. */
export interface ViewHandle {
  unmount(): void;
}

/** A shown race event; the frame's log entry as it is (no copy). */
export interface ViewLogEntry {
  id: number;
  /** The race clock when the event came. */
  at_ms: number;
  text: string;
}

/** A race event of the shown lanes or of the whole race, as it came, with
 * the text a log shows for it (`null`: none) and the race clock then. */
export interface ViewAnnouncement {
  event: Announcement;
  text: string | null;
  at_ms: number;
}

/** Where the data comes from: the race, a replay of a saved run, or the
 * sample race of a preview. */
export type ViewSource = 'live' | 'replay' | 'sample';

/** The area a view has, in CSS pixels. */
export interface ViewArea {
  readonly width: number;
  readonly height: number;
}

/** The lanes a view shows. */
export interface ViewLanes {
  /** Counted from 0. */
  readonly shown: readonly number[];
  /** Whether the frame lets the driver choose other lanes. */
  readonly canChoose: boolean;
  /** Opens the frame's lane choice. */
  choose(): void;
}

/** The look the view is shown in. */
export interface ViewLook {
  readonly scheme: 'light' | 'dark';
  readonly language: Language;
  /** Changes with the colour scheme, the theme and a preview's theme: when
   * it changes, what was read with `value` may have changed too. */
  readonly revision: string;
  /** A public design value (its name without `--`) as computed now;
   * `null` for an internal or unknown one, or one without a value. */
  value(name: string): string | null;
  /** The theme's logo; `null`: SlotPilot's. */
  readonly logo: string | null;
  /** The track's logo; `null`: it has none, or the display hides it. */
  readonly trackLogo: string | null;
}

/** What a view is given. Every field reads the frame's state now; a view
 * with Svelte reads it in its template, any other one hears of changes
 * through `subscribe`. */
export interface ViewApi {
  /** `VIEW_API`. */
  readonly api: number;
  /** Always the canonical id, also when the link named an older one. */
  readonly id: ViewId;
  /** The race as it stands, or the replay's moment; never `null` while
   * mounted. */
  readonly snapshot: Snapshot;
  readonly status: Status | null;
  readonly source: ViewSource;
  /** A preview in a frame: the view acts on nothing. */
  readonly preview: boolean;
  /** Whether the connection to the service stands. */
  readonly connected: boolean;
  /** The area the view has, in CSS pixels; today the window's inner size. */
  readonly area: ViewArea;
  readonly lanes: ViewLanes;
  /** The race events of the shown lanes and of the race that have a text,
   * newest first (at most 12). The single source of truth of what a log
   * shows: it empties when a race starts anew, a replay begins or ends, or
   * a replay jumps. Only for views that show lanes; otherwise always
   * empty. */
  readonly log: readonly ViewLogEntry[];
  /** Calls `listener` with every race event of the shown lanes and of the
   * race, with its text or `null`, as they come; only for views that show
   * lanes. Returns the function that stops it. */
  onAnnouncement(listener: (announcement: ViewAnnouncement) => void): () => void;
  readonly look: ViewLook;
  readonly speed: SpeedMode;
  /** The ghost to drive against; only for views with a ghost, else `null`. */
  readonly ghost: GhostSetup | null;
  /** The view's own settings, by the description of its entry: each valid
   * value given, else its default. */
  readonly options: Readonly<FormValues>;
  /** Calls `listener` after any change of the fields above; for views
   * without Svelte. Returns the function that stops it. */
  subscribe(listener: () => void): () => void;
}
