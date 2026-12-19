// The frame's side of the view interface (viewApi.ts): `ViewContext`
// gives a race view what the frame (ViewPage.svelte) holds, read through
// the frame's own source functions at each access, without copies: the
// snapshot of each tick is handed on as it is. Svelte views read its
// fields in their templates and follow them like any state; other views
// hear of changes through `subscribe`, which watches the sources in an
// effect only while someone listens. The frame hands on the race events it
// hears (`announce`), and a built-in view gets what is never published
// (`BuiltinViewApi`): the texts, the login and race control's commands,
// chaos for everyone among them; a built-in block the same
// (`BuiltinBlockApi`, given by `BlockContext`), but of the commands only
// those its entry says it gives (`blockCommands`). See
// docs/development/views.md.

import { untrack, type Snippet } from 'svelte';
import type { Role } from '../api';
import { designValue } from '../designValues';
import { formatLapTime, formatRaceClock } from '../format';
import type { FormDescription, FormValues } from '../form/described';
import type { Language, Translate } from '../i18n';
import { laneLabel } from '../lanes';
import type { ClientMessage, ErrorCode, Snapshot, Status } from '../protocol';
import { isCountingDown } from '../startLights';
import type { GhostSetup } from './ghost';
import { shownLogo } from './logo';
import { viewOptions } from './options';
import { phoneButtons, toggleHeldBy } from './phone';
import { mayPressChaos } from './preview';
import type { SpeedMode } from './speed';
import type { BlockApi } from './blockApi';
import type { BlockCommandKind } from './blockEntries';
import type { ViewEntry } from './directory';
import {
  VIEW_API,
  VIEW_FEATURES,
  type ViewAnnouncement,
  type ViewApi,
  type ViewArea,
  type ViewFormat,
  type ViewId,
  type ViewLanes,
  type ViewLogEntry,
  type ViewLook,
  type ViewPlugin,
  type ViewReplay,
  type ViewSource,
} from './viewApi';

/** What a built-in view or block gets besides its interface; never
 * published. */
interface BuiltinExtras {
  /** The texts of SlotPilot in the view's language. */
  readonly t: Translate;
  readonly commands: BuiltinCommands;
  /** What the display is logged in as; `null`: no one, and always in a
   * preview. */
  readonly login: Role | null;
}

/** What a built-in view gets besides the interface; never published. */
export interface BuiltinViewApi extends ViewApi, BuiltinExtras {
  /** Reads every source of the interface, for the watch of the blocks of
   * a layout (`BlockContext`); no part of the interface. */
  track(): void;
}

/** What a built-in block gets besides the interface; never published. */
export interface BuiltinBlockApi extends BlockApi, BuiltinExtras {
  /** Where the image the layout gives the block is served (`image` of the
   * blocks `image` and `logo`, an image of the layout's package); `null`:
   * none. */
  readonly image: string | null;
}

/** Race control's command buttons as the frame renders them; `locked`:
 * none can be pressed yet. */
export type RaceControl = Snippet<[locked?: boolean]>;

/** The commands a built-in view may give, which the view interface never
 * has: chaos for everyone, race control's only with its login. */
export interface BuiltinCommands {
  /** Race control's buttons, while they show on this view: in place of the
   * chaos button, at the bracket's bottom; `null`: not now, and never in a
   * preview. */
  readonly raceControl: RaceControl | null;
  /** The phone's own buttons: chaos while a run is under way, pause and
   * resume only for race control; none in a preview or a replay. */
  readonly buttons: { chaos: boolean; toggle: 'pause' | 'resume' | null };
  /** Why the phone's pause or resume is held back now; `null`: it is not. */
  readonly toggleHeld: string | null;
  /** Why the service refused the last command. */
  readonly error: ErrorCode | null;
  /** Whether a run broken off waits to be recovered. */
  readonly recovery: boolean;
  /** Whether the frame warns that the connection is lost. */
  readonly lost: boolean;
  /** Calls chaos: anyone may, without a login, but not in a preview nor
   * while a replay shows. */
  chaos(): void;
  /** Pauses or resumes, as the phone's button says, unless held back. */
  toggle(): void;
}

/** Where a `ViewContext` reads the commands of a built-in view. */
export interface CommandSources {
  /** The login the view acts as; none in a preview. */
  role: () => Role | null;
  /** Race control's buttons while the frame shows them on this view. */
  raceControl: () => RaceControl | null;
  error: () => ErrorCode | null;
  lost: () => boolean;
  /** Sends a message over the frame's connection. */
  send: (message: ClientMessage) => void;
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
  /** How the replay shown plays; none unless given. */
  replay?: () => ViewReplay | null;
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
  /** Whether the display shows its logo (the link's or preset's
   * `track_logo`). */
  showLogo: () => boolean;
  speed: () => SpeedMode;
  ghost: () => GhostSetup | null;
  /** The description of the entry's own settings. */
  settings: () => FormDescription;
  /** Its own settings as the link or preset gives them, unchecked. */
  options: () => Readonly<Record<string, string>>;
  /** The plugin the view is of; none unless given. */
  plugin?: () => ViewPlugin | null;
  t: Translate;
  commands: CommandSources;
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

/** The listeners of `subscribe`: one watch of what `read` reads while
 * there is any, made with the first listener and ended with the last. */
export class Subscribers {
  #watch: Watch;
  #read: () => void;
  #listeners = new Set<() => void>();
  #stopWatching: (() => void) | null = null;

  constructor(watch: Watch, read: () => void) {
    this.#watch = watch;
    this.#read = read;
  }

  subscribe(listener: () => void): () => void {
    // A listener of its own, so that the same function twice is two.
    const own = () => listener();
    this.#listeners.add(own);
    if (this.#stopWatching === null) {
      this.#stopWatching = this.#watch(this.#read, () =>
        callEach(this.#listeners, (each) => each()),
      );
    }
    return () => {
      if (!this.#listeners.delete(own) || this.#listeners.size > 0) return;
      this.#stopWatching?.();
      this.#stopWatching = null;
    };
  }
}

/** Whether the view interface has the addition `feature`. */
export function hasFeature(feature: string): boolean {
  return VIEW_FEATURES.includes(feature);
}

/** What the frame gives a race view, read from its sources. */
export class ViewContext implements BuiltinViewApi {
  readonly api = VIEW_API;
  readonly lanes: ViewLanes;
  readonly look: ViewLook;
  readonly format: ViewFormat;
  readonly commands: BuiltinCommands;

  #sources: ViewSources;
  #options: FormValues;
  #subscribers: Subscribers;
  #heard = new Set<(announcement: ViewAnnouncement) => void>();

  constructor(sources: ViewSources, watch: Watch = effectWatch) {
    this.#sources = sources;
    this.#subscribers = new Subscribers(watch, () => this.track());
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
      get shownLogo() {
        return shownLogo(sources.showLogo(), sources.trackLogo(), sources.logo(), sources.scheme());
      },
    };
    this.format = {
      lapTime: (ms) => formatLapTime(ms),
      raceClock: (ms) => formatRaceClock(ms),
      laneName: (lane) => laneLabel(sources.snapshot().track.lanes, lane, sources.t),
    };
    this.commands = builtinCommands(sources);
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

  get replay(): ViewReplay | null {
    return this.#sources.replay?.() ?? null;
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

  get plugin(): ViewPlugin | null {
    return this.#sources.plugin?.() ?? null;
  }

  has(feature: string): boolean {
    return hasFeature(feature);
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

  get login(): Role | null {
    return this.#sources.commands.role();
  }

  /** Reads every source of the interface, for the watch of `subscribe`
   * and of the blocks' (`BlockContext`); no part of the interface. */
  track(): void {
    const sources = this.#sources;
    sources.id();
    sources.snapshot();
    sources.status();
    sources.source();
    sources.replay?.();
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
    sources.showLogo();
    sources.speed();
    sources.ghost();
    sources.settings();
    sources.options();
    sources.plugin?.();
  }

  subscribe(listener: () => void): () => void {
    return this.#subscribers.subscribe(listener);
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

/** The commands of a built-in view over `sources`, each read anew. */
function builtinCommands(sources: ViewSources): BuiltinCommands {
  const given = sources.commands;
  const replay = () => sources.source() !== 'live';
  const buttons = () => {
    const snapshot = sources.snapshot();
    return phoneButtons(
      snapshot.state,
      given.role(),
      isCountingDown(snapshot.start_lights ?? null),
      // A preview has no buttons of its own, as a replay.
      replay() || sources.preview(),
    );
  };
  const held = (toggle: 'pause' | 'resume' | null) =>
    toggleHeldBy(toggle, sources.snapshot(), sources.status()?.devices ?? [], sources.t);
  return {
    get raceControl() {
      return sources.preview() ? null : given.raceControl();
    },
    get buttons() {
      return buttons();
    },
    get toggleHeld() {
      return held(buttons().toggle);
    },
    get error() {
      return given.error();
    },
    get recovery() {
      return sources.status()?.recovery != null;
    },
    get lost() {
      return given.lost();
    },
    chaos() {
      if (mayPressChaos(sources.preview(), replay())) given.send({ type: 'chaos' });
    },
    toggle() {
      const toggle = buttons().toggle;
      if (toggle !== null && held(toggle) === null) given.send({ type: toggle });
    },
  };
}

/** No buttons of the phone's. */
const NO_BUTTONS = { chaos: false, toggle: null } as const;

/** The commands a block of a layout gets of the view's `commands`: only
 * those its entry says it gives (`gives`, `BlockEntry.commands`), each
 * still as the login allows (a layout grants no right).
 * - `none`: no commands at all;
 * - `chaos` (the chaos button): chaos, and race control's buttons in its
 *   place where the layout has them there (`controls` `chaos`, as the
 *   chaos view);
 * - `race_control` (race control's bar, the phone): every command, race
 *   control's buttons where the layout has them in a block of their own
 *   (`controls` `block`); elsewhere they are the frame's.
 * Both are read anew at every access. */
export function blockCommands(
  commands: BuiltinCommands,
  gives: () => BlockCommandKind,
  controls: () => ViewEntry['controls'],
): BuiltinCommands {
  const may = (kind: Exclude<BlockCommandKind, 'none'>) => {
    const given = gives();
    return given === kind || given === 'race_control';
  };
  return {
    get raceControl() {
      const given = gives();
      const place = given === 'chaos' ? 'chaos' : given === 'race_control' ? 'block' : null;
      return place !== null && controls() === place ? commands.raceControl : null;
    },
    get buttons() {
      if (!may('chaos')) return NO_BUTTONS;
      const buttons = commands.buttons;
      return may('race_control') ? buttons : { chaos: buttons.chaos, toggle: null };
    },
    get toggleHeld() {
      return may('race_control') ? commands.toggleHeld : null;
    },
    get error() {
      return may('chaos') ? commands.error : null;
    },
    get recovery() {
      return may('chaos') && commands.recovery;
    },
    get lost() {
      return commands.lost;
    },
    chaos() {
      if (may('chaos')) commands.chaos();
    },
    toggle() {
      if (may('race_control')) commands.toggle();
    },
  };
}
