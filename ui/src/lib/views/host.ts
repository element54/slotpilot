// How the frame around a race view (ViewPage.svelte) hosts it: which
// screen shows, the view or one of the frame's own (`shownScreen`), which
// lanes it shows and whether they are chosen on the display
// (`laneChoiceOf`), which view it shows for a design (`shownEntry`), where the data comes from (`viewSource`), and the
// mounting of a view in its element by the contract of viewApi.ts, also of
// one whose module is loaded first, catching what a view throws
// (`ViewHosting`, which ViewHost.svelte drives). Pure TypeScript, tested
// without a DOM. See docs/development/views.md, "What the frame keeps" and
// "Mounting".

import { SAMPLE_RESULT } from '../preview';
import type { HeardEvents } from './announce';
import { defaultView, viewEntry, type ViewEntry, type ViewId } from './directory';
import { appendLog, type LogEntry } from './events';
import { lanesChangeable, phoneLanes } from './phone';
import type { ViewApi, ViewHandle, ViewSource } from './viewApi';

/** The entry of the view the frame shows for `design`: the layout
 * editor's draft while it draws one, else the design's entry, else (a
 * layout switched off or deleted) the TV big screen. The frame asks what
 * the view can do (slide show, rain, ghost, keys, the next design) of this
 * entry and its id, not of `design`, so that the fallback behaves as the TV
 * big screen in full. */
export function shownEntry(design: ViewId, draft: ViewEntry | null): ViewEntry {
  return draft ?? viewEntry(design) ?? defaultView();
}

/** The id the frame asks what the view shown can do: that of `entry`
 * (`shownEntry`), but the link's own while that view is `pending` (a
 * package's view not loaded yet), which waits as it is: no slide show, no
 * step to another design. */
export function shownDesign(design: ViewId, pending: boolean, entry: ViewEntry): ViewId {
  return pending ? design : entry.id;
}

/** The screen the frame shows after a run or a heat, as `resultScreen`
 * (heatScreen.ts) gives it for this display; `null`: none. */
export type ResultShown = 'winner' | 'heat' | 'bracket' | 'evening' | 'day' | null;

/** What fills the frame: the message that there is nothing to show, the
 * phone's lane choice, the view, or one of the frame's screens (the bracket,
 * the evening's plan and the day closed as results, the slide show, the message that no
 * lane is shown, the winner or a heat's finish). */
export type FrameScreen =
  'message' | 'pick' | 'view' | 'bracket' | 'evening' | 'day' | 'slideshow' | 'no_lanes' | 'result';

/** What the frame's choice of a screen depends on. */
export interface ScreenInput {
  /** Whether there is a snapshot to show. */
  snapshot: boolean;
  /** Whether the lane choice is open. */
  choosing: boolean;
  entry: Pick<ViewEntry, 'covered' | 'controls'>;
  result: ResultShown;
  /** Whether a slide is there to show, and whether the display is idle
   * enough for the slide show. */
  slide: boolean;
  idle: boolean;
  /** How many lanes the view shows. */
  lanes: number;
  /** Whether race control's commands show. */
  commands: boolean;
}

/** The screen the frame shows, and whether race control's commands lie
 * over it (`overlay`).
 *
 * Without a snapshot the frame says so, and the lane choice comes before
 * anything else. A view the frame's screens never cover (`covered: false`)
 * comes next; for every other view the frame's screens come first, in this
 * order: the bracket, the evening's plan and the day closed as results, the slide show, the
 * message that no lane is shown, the winner and a heat's finish, and only
 * then the view. The commands lie over the view and over the message about
 * the lanes, for views that have them in the frame's overlay (`controls`:
 * `overlay`, or `phone` beside the phone's own buttons); the result
 * screens and the slide show have them in their footer, and a layout with
 * a block of commands (`block`) has them in that block, never over it. */
export function shownScreen(input: ScreenInput): { screen: FrameScreen; overlay: boolean } {
  const screen = screenOf(input);
  const controls = input.entry.controls;
  const overlay =
    input.commands &&
    (controls === 'overlay' || controls === 'phone') &&
    (screen === 'view' || screen === 'no_lanes');
  return { screen, overlay };
}

function screenOf(input: ScreenInput): FrameScreen {
  if (!input.snapshot) return 'message';
  if (input.choosing) return 'pick';
  if (!input.entry.covered) return 'view';
  if (input.result === 'bracket') return 'bracket';
  if (input.result === 'evening') return 'evening';
  if (input.result === 'day') return 'day';
  if (input.slide && input.idle) return 'slideshow';
  if (input.lanes === 0) return 'no_lanes';
  if (input.result === 'winner' || input.result === 'heat') return 'result';
  return 'view';
}

/** How far race control's buttons and the bar of a replay over a view stand
 * from the window's bottom (`.commands-overlay` and `.replay-overlay` in
 * ViewPage.svelte), and the gap a view leaves to them and to what stands at
 * the top, in CSS pixels. */
const BELOW = 16;
const GAP = 8;

/** Where something ends, or a second one begins below it, `end` CSS pixels
 * from the window's top; 0 where nothing stands (`end` 0). */
export function roomAbove(end: number): number {
  return end > 0 ? end + GAP : 0;
}

/** What a view leaves free at the window's bottom for the buttons or the
 * bar over it, `height` CSS pixels high; nothing while they do not show
 * (`height` 0), so that the view is then as without them. */
export function roomBelow(height: number): number {
  return height > 0 ? BELOW + height + GAP : 0;
}

/** What a view leaves free of the window for what the frame lays over it,
 * in CSS pixels. */
export interface ViewRoom {
  /** At the top for the lamps of a pause, the notice of a replay and that
   * of a lost connection. */
  top: number;
  /** At the bottom for race control's buttons or the bar of a replay. */
  bottom: number;
}

/** What the frame lays over a view now. */
export interface OverView {
  /** Where the lowest of what stands at the top ends (the small lamps of a
   * pause, the notices), from the window's top; 0: nothing. */
  above: number;
  /** How high race control's buttons or the bar of a replay are; 0: none
   * show. */
  below: number;
  /** Whether a start is under way: the lights count down or are green. */
  starting: boolean;
}

/** The room a view leaves, `before` the room it left until now. While a
 * start is under way the view stands still, also where the lamps of the
 * pause are gone and the buttons go at green: it keeps the room it has
 * until the lights are off. A view opened in the countdown takes that of
 * the buttons and of a replay's notice and bar as soon as they are
 * measured. */
export function viewRoom(before: ViewRoom, over: OverView): ViewRoom {
  const top = roomAbove(over.above);
  const bottom = roomBelow(over.below);
  if (over.starting) return { top: before.top || top, bottom: before.bottom || bottom };
  return { top, bottom };
}

/** Whether the bar of a replay over a view stays, so that the view leaves
 * it room: always for the display's own replay, for race control's on every
 * display while it is paused. The bar that only comes while the mouse moves
 * lies over the view, which would jump with every move otherwise. */
export function replayBarStays(replay: { scope: 'own' | 'all'; paused: boolean }): boolean {
  return replay.scope === 'own' || replay.paused;
}

/** The lanes a view shows and the frame's choice of them. */
export interface LaneChoice {
  /** The lanes shown, counted from 0; `null`: all. */
  lanes: number[] | null;
  /** Whether the frame asks for the lanes now (its screen `pick`). */
  choosing: boolean;
  /** Whether the driver may choose other lanes (`ViewApi.lanes.canChoose`). */
  canChoose: boolean;
  /** The choice the lane choice starts from; `null`: none, or a view whose
   * lanes only the link gives. */
  choice: { lanes: number[] | null; fixed: boolean } | null;
}

/** The lanes a view shows, by its entry (`laneChoice`), the lanes of the
 * link (`link`; `null`: none given), those chosen on this display before
 * (`remembered`, as `rememberedLanes` keeps them) and whether the driver is
 * picking them now. A view that picks shows the lanes of its link, else
 * those chosen before; with neither it asks. A preview shows all lanes, or
 * those of its link, and asks for none; lanes of the link are not to be
 * changed. Every other view shows the lanes of its link as they are. */
export function laneChoiceOf(
  entry: Pick<ViewEntry, 'laneChoice'>,
  link: number[] | null,
  remembered: string | null,
  preview: boolean,
  picking: boolean,
): LaneChoice {
  if (entry.laneChoice !== 'pick') {
    return { lanes: link, choosing: false, canChoose: false, choice: null };
  }
  const choice = phoneLanes(link, preview ? 'all' : remembered);
  return {
    lanes: choice?.lanes ?? null,
    choosing: picking || choice === null,
    canChoose: !preview && lanesChangeable(choice),
    choice,
  };
}

/** Where what a view shows comes from: the race, a replay of a saved run,
 * or the sample race (the replay of result 0, as previews show it). */
export function viewSource(replay: { result: number } | null): ViewSource {
  if (replay === null) return 'live';
  return replay.result === SAMPLE_RESULT ? 'sample' : 'replay';
}

/** How many race events a view's log keeps. */
export const LOG_LENGTH = 12;

/** The frame's log after it heard `heard`: emptied when a race starts
 * anew, then the new entries first, at most `LOG_LENGTH`. The log a view
 * reads (`ViewApi.log`) is this one as it is; unchanged when nothing new
 * came, so that a view is not told of a change. */
export function heardLog(
  log: LogEntry[],
  heard: Pick<HeardEvents, 'anew' | 'entries'>,
): LogEntry[] {
  if (heard.entries.length > 0) return appendLog(heard.anew ? [] : log, heard.entries, LOG_LENGTH);
  return heard.anew && log.length > 0 ? [] : log;
}

/** Whether nothing is mounted, a view is, or the last one failed to mount. */
export type HostState = 'empty' | 'mounted' | 'failed';

/** Mounts a view at a time in `target`, by the contract of viewApi.ts.
 *
 * `show` unmounts the view shown before it mounts another, and does
 * nothing for the module and interface already shown, so that a view is
 * never mounted twice. A module loaded later (`DeferredModule`, a plugin's)
 * is loaded first, with the interface it is to be mounted with, and
 * mounted once it came, unless another was shown or the host cleared
 * meanwhile. Should a view's `mount` or `unmount` throw, or its module not
 * load, the error goes to the console and whatever the view left in
 * `target` goes too; a failed mount or load leaves the state `failed` (the
 * frame says the view cannot be shown) and is not tried again until
 * another module or interface is to be shown or the host was cleared, and
 * a failed unmount does not keep the next mount from being tried. */
export class ViewHosting<V extends ViewApi = ViewApi> {
  #target: HTMLElement;
  #onstate: (state: HostState) => void;
  #state: HostState = 'empty';
  #shown: { module: HostedModule<V>; view: V } | null = null;
  #handle: ViewHandle | null = null;
  #what: string;

  /** `onstate` hears of every change of `state`; `what` names what is
   * mounted in the console's messages. */
  constructor(
    target: HTMLElement,
    onstate: (state: HostState) => void = () => {},
    what = 'A race view',
  ) {
    this.#target = target;
    this.#onstate = onstate;
    this.#what = what;
  }

  get state(): HostState {
    return this.#state;
  }

  /** Shows `module` with `view`, in place of what was shown. */
  show(module: HostedModule<V>, view: V): void {
    if (this.#shown?.module === module && this.#shown.view === view) return;
    this.clear();
    const shown = { module, view };
    this.#shown = shown;
    if (!isDeferred(module)) {
      this.#mount(module, view);
      return;
    }
    let loading: Promise<ViewModuleOf<V>>;
    try {
      loading = module.load(view);
    } catch (error) {
      loading = Promise.reject(error);
    }
    loading.then(
      (loaded) => {
        if (this.#shown === shown) this.#mount(loaded, view);
      },
      (error: unknown) => {
        if (this.#shown !== shown) return;
        console.error(`${this.#what} failed to load:`, error);
        this.#set('failed');
      },
    );
  }

  #mount(module: ViewModuleOf<V>, view: V): void {
    try {
      this.#handle = module.mount(this.#target, view);
    } catch (error) {
      console.error(`${this.#what} failed to mount:`, error);
      this.#target.replaceChildren();
      this.#set('failed');
      return;
    }
    this.#set('mounted');
  }

  /** Unmounts the view shown, if any. */
  clear(): void {
    const handle = this.#handle;
    this.#handle = null;
    this.#shown = null;
    if (handle !== null) {
      try {
        handle.unmount();
      } catch (error) {
        console.error(`${this.#what} failed to unmount:`, error);
        this.#target.replaceChildren();
      }
    }
    this.#set('empty');
  }

  #set(state: HostState): void {
    if (state === this.#state) return;
    this.#state = state;
    this.#onstate(state);
  }
}

/** A module that mounts with the interface `V`: a `ViewModule` (viewApi.ts)
 * for `ViewApi`, or one of a built-in view that takes what only those get. */
export interface ViewModuleOf<V extends ViewApi> {
  mount(target: HTMLElement, view: V): ViewHandle;
}

/** A module that is loaded first, a plugin's (pluginModules.ts): `load`
 * gives it, with the interface it is to be mounted with, or fails. */
export interface DeferredModule<V extends ViewApi> {
  load(view: V): Promise<ViewModuleOf<V>>;
}

/** What a host shows: a module at hand, or one loaded first. */
export type HostedModule<V extends ViewApi> = ViewModuleOf<V> | DeferredModule<V>;

function isDeferred<V extends ViewApi>(module: HostedModule<V>): module is DeferredModule<V> {
  return !('mount' in module) && 'load' in module;
}
