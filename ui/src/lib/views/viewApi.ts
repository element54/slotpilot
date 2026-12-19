// The interface a race view is given: what the frame around it
// (ViewPage.svelte) tells it, and the contract by which the frame shows it
// in an element and takes it away again. Plain TypeScript without Svelte,
// texts or commands, published as it is for the views of plugins: only
// types, the version and the list of features, which a guard test holds
// to. The frame's side is `ViewContext` (viewContext.svelte.ts); see
// docs/development/views.md, "The version".

import { extensionApi } from '../designValues';
import type { FormValues } from '../form/described';
import type { Language, Text } from '../i18n';
import type { Announcement, Snapshot, Status } from '../protocol';
import type { GhostSetup } from './ghost';
import type { SpeedMode } from './speed';

/** The id of a view: a built-in's, later a package's. */
export type ViewId = string;

/** A text for people: one for every language, or one per language code
 * (`{"de": "Tafel", "en": "Board"}`), as a plugin's manifest names its
 * views and blocks. */
export type { Text };

/** The version of the view interface: the one version of the extension
 * interface, which a package names as its `api`. It rises only with a
 * change that breaks views; an addition keeps it and is named in
 * `VIEW_FEATURES`. */
export const VIEW_API: number = extensionApi;

/** The additions to the interface since its version came, by name, which a
 * view asks for with `has` and a plugin names in its manifest's `features`
 * when it needs them; the service's list (`FEATURES` of the store's
 * plugin_file.rs) is the same, which a test holds to. Empty in version 1. */
export const VIEW_FEATURES: readonly string[] = [];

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

/** How a replay plays (`source` `replay` or `sample`). */
export interface ViewReplay {
  readonly paused: boolean;
  /** How many times as fast as the race it plays: 1, 2, 4, …. */
  readonly speed: number;
}

/** Times and names written as SlotPilot's own views write them, in the
 * display's language. */
export interface ViewFormat {
  /** A lap time: `4.000` below a minute, `1:04.321` from a minute; `–`
   * for none. */
  lapTime(ms: number | null): string;
  /** The race clock: `02:21.4`, or `1:02:21.4` from an hour. */
  raceClock(ms: number): string;
  /** What a view calls a lane (counted from 0): its driver, else the
   * lane's name in the track profile, else its number (`Lane 2`). */
  laneName(lane: number): string;
}

/** The plugin a view or block is of. */
export interface ViewPlugin {
  /** Its id, `<package>/<plugin>` (`lap-board/board`). */
  readonly id: string;
  /** Its package's version. */
  readonly version: string;
  /** The values of the plugin's settings an administrator gave, else
   * their defaults, by key; a setting with neither is left out. */
  readonly settings: Readonly<Record<string, string | number | boolean>>;
}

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
  /** The one logo the views built in show: the track's, else the theme's,
   * else SlotPilot's for the colour scheme (an address in every case);
   * `null`: the display hides it. Should it not load, try the theme's
   * (`logo`), then SlotPilot's. */
  readonly shownLogo: string | null;
}

/** What a view is given. Every field reads the frame's state now; a view
 * with Svelte reads it in its template, any other one hears of changes
 * through `subscribe`. */
export interface ViewApi {
  /** The version of the interface (`VIEW_API`), the `api` a plugin's
   * manifest names: it rises only with a change that breaks views; what
   * is added since is asked for with `has`. */
  readonly api: number;
  /** Always the canonical id, also when the link named an older one. */
  readonly id: ViewId;
  /** The race as it stands, or the replay's moment; never `null` while
   * mounted. */
  readonly snapshot: Snapshot;
  readonly status: Status | null;
  readonly source: ViewSource;
  /** How the replay plays; `null` for the race (`source` `live`). */
  readonly replay: ViewReplay | null;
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
  /** The plugin the view is of: its id, version and settings; `null` for
   * a view built in. */
  readonly plugin: ViewPlugin | null;
  readonly format: ViewFormat;
  /** Whether the interface has the addition `feature` (`VIEW_FEATURES`). */
  has(feature: string): boolean;
  /** Calls `listener` after any change of the fields above; for views
   * without Svelte. Returns the function that stops it. */
  subscribe(listener: () => void): () => void;
}
