/** Answers the service's probes, which measure how long a pass takes to
 * show: after a snapshot with a pass the service sends `probe`, and each
 * display answers with `probe_ack` once it has drawn that snapshot. */
import type { ClientMessage } from './protocol';
import { formatLanes } from './views/route';

/** How a display names itself to the service: `control` for race
 * control, else the view's id and its lanes counted from 1, if not all
 * (`slotpilot-tv 1,3`), as its link names them. */
export function displayName(view: string | null, lanes: number[] | null): string {
  if (view === null) return 'control';
  return lanes === null ? view : `${view} ${formatLanes(lanes)}`;
}

/** Runs `then` once the browser has drawn what changed: after the next
 * frame was painted. Hidden pages draw nothing and so never answer. */
function afterPaint(then: () => void) {
  requestAnimationFrame(() => setTimeout(then, 0));
}

/** Answers probe `id` once drawn; a page that shows no display (`null`)
 * does not answer. */
export function answerProbe(
  id: number,
  display: string | null,
  send: (message: ClientMessage) => void,
  schedule: (then: () => void) => void = afterPaint,
) {
  if (display === null) return;
  schedule(() => send({ type: 'probe_ack', id, display }));
}
