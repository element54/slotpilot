// The logic of the help button beside a label or heading (HelpTip.svelte):
// when its text shows, where it shows, and that only one shows at a time.

/** Whether a help text shows: not at all, while the mouse is over the
 * button or its text or the keyboard's focus is on the button (`peek`), or
 * until it is closed (`pinned`, after a click or tap). */
export type HelpState = 'closed' | 'peek' | 'pinned';

export type HelpEvent =
  /** The mouse came over the button or its text, or the keyboard's focus
   * came to the button. */
  | { kind: 'enter' }
  /** The mouse left both, or the focus left the button. */
  | { kind: 'leave' }
  /** The button was clicked or tapped, or pressed with Enter or Space
   * (`keyboard`). */
  | { kind: 'click'; keyboard: boolean }
  /** Escape, a click elsewhere, focus moved to another field, or another
   * help opened. */
  | { kind: 'close' };

/** The state after `event`. A click keeps a text the mouse shows open; a
 * second click, or Enter on a text the focus shows, closes it. */
export function helpAfter(state: HelpState, event: HelpEvent): HelpState {
  switch (event.kind) {
    case 'enter':
      return state === 'closed' ? 'peek' : state;
    case 'leave':
      return state === 'peek' ? 'closed' : state;
    case 'click':
      if (event.keyboard) return state === 'closed' ? 'pinned' : 'closed';
      return state === 'pinned' ? 'closed' : 'pinned';
    case 'close':
      return 'closed';
  }
}

/** How long the text stays after the mouse left the button, so that it can
 * move across the gap onto the text. */
export const LEAVE_DELAY_MS = 150;

/** Room kept free at the window's edges, in pixels. */
export const EDGE = 8;
/** The gap between the button and its text, in pixels. */
export const GAP = 6;

interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** Where the text of size `size` goes for a button at `button` in a window
 * of `window` (all in pixels, as `getBoundingClientRect` gives them): below
 * the button, above it when there is no room below but more above, and
 * centred on it, but moved so that it stays inside the window. */
export function helpPlace(
  button: Box,
  size: { width: number; height: number },
  window: { width: number; height: number },
): { left: number; top: number; above: boolean } {
  const below = window.height - EDGE - (button.bottom + GAP);
  const overhead = button.top - GAP - EDGE;
  const above = size.height > below && overhead > below;
  const top = above
    ? Math.max(EDGE, button.top - GAP - size.height)
    : Math.max(EDGE, button.bottom + GAP);
  const centred = (button.left + button.right) / 2 - size.width / 2;
  const left = Math.max(EDGE, Math.min(centred, window.width - EDGE - size.width));
  return { left, top, above };
}

/** Closes the help text that shows now; only one shows at a time. */
let shown: (() => void) | null = null;

/** Notes that the help with `close` opened; the one open before closes. */
export function helpOpened(close: () => void): void {
  if (shown !== null && shown !== close) shown();
  shown = close;
}

/** Notes that the help with `close` closed. */
export function helpClosed(close: () => void): void {
  if (shown === close) shown = null;
}
