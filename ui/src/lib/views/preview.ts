// A race view as a preview (`preview=1`), in a frame of another page
// (PreviewFrame.svelte, lib/preview.ts): it shows, and acts on nothing.
// The frame has the cookie of whoever is logged in, an administrator on
// the extensions page; without this, Enter in a preview would start a
// race, and the chaos button calls chaos even without a login. So a
// preview takes no login (no race control's buttons or keys), steps to no
// other design by key or swipe, calls no chaos, makes no sound (no
// question about it, no tones, no speech, no alarm), shows no slide show,
// keeps no screen on and leaves its link as it is. ViewPage.svelte asks these at each path;
// the menu, the replay's notice and bar and the arm screen it leaves out
// itself. The layout editor's preview opens the view `LAYOUT_DRAFT_VIEW`
// (only with `preview=1`), which draws the draft the editor sends
// (`drawsLayoutDraft`).

import type { Role } from '../api';
import type { ClientMessage, DeviceStatus, RaceCommand, Replay, Snapshot } from '../protocol';
import { replaySounds, type ReplayPosition } from '../replay';
import {
  asksMetreLaps,
  changesDrivers,
  drawAgain,
  keyCommand,
  notesPositions,
  showsRaceCommands,
} from './raceCommands';
import type { ViewId } from './directory';
import { canonicalViewAddress, controlsHideable, viewUrl, type ViewSettings } from './route';
import { hasSlideshow, isIdle } from './slideshow';
import { arrowStep, swipeStep, type Step } from './switch';
import { LAYOUT_DRAFT_VIEW } from './viewIds';

/** The login a view acts as: none in a preview. */
export function viewRole(preview: boolean, role: Role | null): Role | null {
  return preview ? null : role;
}

/** The login that decides what a view offers race control, buttons, dialogs
 * and keys: none on a display that does without them (`controls` off), but
 * where they are the content of the view. The side menu and the phone's own
 * buttons go by the login itself. */
export function controlRole(role: Role | null, design: ViewId, controls: boolean): Role | null {
  return controls || !controlsHideable(design) ? role : null;
}

/** What a key does on a view: a command of race control, a step to
 * another design, or nothing (`null`). */
export type KeyAction = { command: RaceCommand } | { step: Step } | null;

/** What `key` does on a view; nothing in a preview. Commands only for a
 * snapshot of the race (not a replay), not while the phone asks for its
 * lanes, and not for a key held down. With the side menu open the keys are
 * the menu's, but the space bar still stops the race. */
export function viewKeyAction(
  key: string,
  view: {
    preview: boolean;
    design: ViewId;
    snapshot: Snapshot | null;
    devices: readonly DeviceStatus[];
    role: Role | null;
    waiting: { asking: boolean; recovery: boolean };
    replay: boolean;
    choosing: boolean;
    repeat: boolean;
    menu: boolean;
  },
): KeyAction {
  if (view.preview) return null;
  if (view.menu) {
    const action = key === ' ' ? viewKeyAction(key, { ...view, menu: false }) : null;
    return action !== null && 'command' in action && action.command === 'pause' ? action : null;
  }
  if (view.snapshot && !view.replay && !view.choosing && !view.repeat) {
    const command = keyCommand(
      key,
      view.design,
      view.snapshot,
      view.devices,
      view.role,
      view.waiting,
    );
    if (command !== null) return { command };
  }
  const step = arrowStep(key);
  return step === null ? null : { step };
}

/** The design step of a swipe by `dx`, `dy` pixels; none in a preview. */
export function viewSwipe(dx: number, dy: number, preview: boolean): Step | null {
  return preview ? null : swipeStep(dx, dy);
}

/** Whether a press of the chaos button (its design's or the phone's)
 * calls chaos: not in a preview, nor while a replay shows. */
export function mayPressChaos(preview: boolean, replay: boolean): boolean {
  return !preview && !replay;
}

/** What decides whether a view offers something to race control. */
interface CommandedView {
  preview: boolean;
  design: ViewId;
  snapshot: Snapshot | null;
  role: Role | null;
  replay: boolean;
  choosing: boolean;
  asking: boolean;
}

/** Whether a view offers race control what `offers` says: never in a
 * preview, not in a replay, while the phone asks for its lanes or the view
 * asks about its sound. */
function offersControl(
  view: CommandedView,
  offers: (design: ViewId, snapshot: Snapshot, role: Role | null) => boolean,
): boolean {
  return (
    !view.preview &&
    view.snapshot !== null &&
    !view.replay &&
    !view.choosing &&
    !view.asking &&
    offers(view.design, view.snapshot, view.role)
  );
}

/** Whether race control's buttons show over a view. */
export function viewShowsCommands(view: CommandedView): boolean {
  return offersControl(view, showsRaceCommands);
}

/** Whether a view asks race control for the metre laps now. */
export function viewAsksMetreLaps(view: CommandedView): boolean {
  return offersControl(view, asksMetreLaps);
}

/** Whether race control may note where the cars stand on a view now. */
export function viewNotesPositions(view: CommandedView): boolean {
  return offersControl(view, notesPositions);
}

/** What draws again on a view who drives when; `null`: nothing now. */
export function viewDrawAgain(view: CommandedView): ClientMessage | null {
  const drawn = view.snapshot && drawAgain(view.design, view.snapshot, view.role);
  return offersControl(view, () => drawn !== null) ? drawn : null;
}

/** Whether race control may change who drives over a view now. */
export function viewChangesDrivers(view: CommandedView): boolean {
  return offersControl(view, changesDrivers);
}

/** Whether the view's sound is on at first: `null` asks (a link with
 * `sound=on`); off without it, and always in a preview. */
export function soundAtStart(sound: boolean, preview: boolean): boolean | null {
  return sound && !preview ? null : false;
}

/** Whether the view keeps its screen on (lib/keepAwake.ts), as every race
 * view does: not in a preview, which is part of another page. */
export function keepsAwake(preview: boolean): boolean {
  return !preview;
}

/** Whether a touch or key may unlock sound and vibration, for the
 * warning of a lost connection and the chaos button's: not in a
 * preview. */
export function mayArm(preview: boolean): boolean {
  return !preview;
}

/** Whether the view plays tones and speaks now (`soundOn`, at 1× in a
 * replay); never in a preview. */
export function speaks(soundOn: boolean | null, preview: boolean, replay: Replay | null): boolean {
  return !preview && soundOn === true && replaySounds(replay);
}

/** Whether the slide show covers the view now: switched on for a design
 * that has it, race control idle in setup, no replay and no choice of
 * lanes; never in a preview. */
export function viewShowsSlideshow(view: {
  preview: boolean;
  slideshow: boolean;
  design: ViewId;
  choosing: boolean;
  replay: boolean;
  snapshot: Snapshot | null;
  recovery: boolean;
}): boolean {
  return (
    !view.preview &&
    view.slideshow &&
    hasSlideshow(view.design) &&
    !view.choosing &&
    !view.replay &&
    isIdle(view.snapshot, view.recovery)
  );
}

/** The link a view writes into the address bar for its settings and its
 * own replay's position; `null`: it leaves it as it is, as a preview
 * does (its link holds `preview=1`, which a view's own link never has). */
export function viewLink(
  preview: boolean,
  settings: ViewSettings,
  ownResult: number | null,
  position: ReplayPosition | null,
): string | null {
  return preview ? null : viewUrl(settings, ownResult, position);
}

/** The address a view puts into the address bar once, as it opens at
 * `pathname` with query string `search`: by the view's id for a link by an
 * older name (`canonicalViewAddress`); `null`: it leaves it as it is, as a
 * preview always does. A preset's address stays as well. */
export function openedLink(preview: boolean, pathname: string, search: string): string | null {
  return preview ? null : canonicalViewAddress(pathname, search);
}

/** Whether a view draws the draft of the layout editor, which the page
 * around its frame sends: only a preview of `LAYOUT_DRAFT_VIEW`. */
export function drawsLayoutDraft(preview: boolean, design: ViewId): boolean {
  return preview && design === LAYOUT_DRAFT_VIEW;
}
