// How the frame around a race view (ViewPage.svelte) hosts it: which
// screen shows, the view or one of the frame's own (`shownScreen`), which
// lanes it shows and whether they are chosen on the display
// (`laneChoiceOf`), where the data comes from (`viewSource`), and the
// mounting of a view in its
// element by the contract of viewApi.ts, catching what a view throws
// (`ViewHosting`, which ViewHost.svelte drives). Pure TypeScript, tested
// without a DOM. See docs/development/views.md, "What the frame keeps" and
// "Mounting".

import { SAMPLE_RESULT } from '../preview';
import type { HeardEvents } from './announce';
import type { ViewEntry } from './directory';
import { appendLog, type LogEntry } from './events';
import { lanesChangeable, phoneLanes } from './phone';
import type { ViewApi, ViewHandle, ViewSource } from './viewApi';

/** The screen the frame shows after a run or a heat, as `resultScreen`
 * (heatScreen.ts) gives it for this display; `null`: none. */
export type ResultShown = 'winner' | 'heat' | 'bracket' | 'evening' | null;

/** What fills the frame: the message that there is nothing to show, the
 * phone's lane choice, the view, or one of the frame's screens (the bracket
 * and the evening's plan as results, the slide show, the message that no
 * lane is shown, the winner or a heat's finish). */
export type FrameScreen =
  'message' | 'pick' | 'view' | 'bracket' | 'evening' | 'slideshow' | 'no_lanes' | 'result';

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
 * order: the bracket and the evening's plan as results, the slide show, the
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
  if (input.slide && input.idle) return 'slideshow';
  if (input.lanes === 0) return 'no_lanes';
  if (input.result === 'winner' || input.result === 'heat') return 'result';
  return 'view';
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
 * never mounted twice. Should a view's `mount` or `unmount` throw, the
 * error goes to the console and whatever the view left in `target` goes
 * too; a failed mount leaves the state `failed` (the frame says the view
 * cannot be shown) and is not tried again until another module or
 * interface is to be shown or the host was cleared, and a failed unmount
 * does not keep the next mount from being tried. */
export class ViewHosting<V extends ViewApi = ViewApi> {
  #target: HTMLElement;
  #onstate: (state: HostState) => void;
  #state: HostState = 'empty';
  #shown: { module: ViewModuleOf<V>; view: V } | null = null;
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
  show(module: ViewModuleOf<V>, view: V): void {
    if (this.#shown?.module === module && this.#shown.view === view) return;
    this.clear();
    this.#shown = { module, view };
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
