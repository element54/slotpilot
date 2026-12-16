// Replays of saved runs on the race views. Race control plays one on every
// display (`replay_start`, steered with `replay_control`, ended with
// `replay_stop`, all race control's); a display plays one for itself when
// its link says `replay=<result id>` (`/view/<design>?replay=…`), over a
// WebSocket of its own that the service serves only that replay on, steered
// without a login. Either way the service sends the message `replay`, whose
// `snapshot` the views show in place of the race. Displays speak and play
// tones only at 1×; a jump says nothing of what it skips.

import type { ClientMessage, Replay, Snapshot } from './protocol';
import type { Translate } from './i18n';
import { formatClock } from './format';
import { isCountingDown } from './startLights';

/** The speeds a replay plays at. */
export const REPLAY_SPEEDS = [1, 2, 4, 8] as const;

/** The saved result a view's link asks to replay for itself
 * (`replay=<id>`); `null` without one. */
export function replayLink(params: URLSearchParams): number | null {
  const result = params.get('replay');
  return result !== null && /^\d+$/.test(result) ? Number(result) : null;
}

/** The query of the WebSocket of a display's own replay of `result`: from
 * its beginning, or (connecting anew) where `replay` stood. */
export function replaySocketQuery(result: number, replay: Replay | null): string {
  const at = replay?.result === result && replay.scope === 'own' ? replay : null;
  const query = `replay=${result}`;
  return at === null ? query : `${query}&at_ms=${at.at_ms}&speed=${at.speed}&paused=${at.paused}`;
}

/** Whether race control may play a replay on every display now: while no
 * run is under way and the start lights do not count down, as the service
 * checks it. */
export function replayMayStart(snapshot: Pick<Snapshot, 'state' | 'start_lights'> | null): boolean {
  return (
    snapshot !== null &&
    (snapshot.state === 'setup' || snapshot.state === 'over') &&
    !isCountingDown(snapshot.start_lights ?? null)
  );
}

/** What a replay shows, for race control: the kind of run and the track. */
export function replayTitle(replay: Replay, t: Translate): string {
  const shown = replay.snapshot;
  const kind = shown.meeting ? t('results.kind.meeting') : t(`kind.${shown.kind}`);
  return `${kind} · ${shown.track.name}`;
}

/** Whether a replay jumped between two of its messages, from `before` to
 * `at` (ms) at `speed`: back, or further ahead than it plays in a few
 * messages' time. */
export function replayJumped(before: number, at: number, speed: number): boolean {
  return at < before || at - before > 1_500 * speed;
}

/** Whether the replay shown moved otherwise than by playing on, from
 * `before` to `next` (either `null` for none): one began, ended or was
 * replaced by another, or it jumped. What a view follows over time, such
 * as the rain, then starts afresh. */
export function replayMoved(before: Replay | null, next: Replay | null): boolean {
  if (before === null || next === null) return before !== next;
  if (before.result !== next.result || before.scope !== next.scope) return true;
  return replayJumped(before.at_ms, next.at_ms, next.speed);
}

/** Where a replay stands or lasts: `01:23`, `1:02:21`. */
export function replayTime(ms: number): string {
  return formatClock(ms, 'down');
}

/** Whether a display speaks and plays tones for the race views now: not
 * while a replay plays faster than the run did. */
export function replaySounds(replay: Replay | null): boolean {
  return replay === null || replay.speed === 1;
}

/** The command that steers a replay. */
export function replayControl(change: {
  speed?: number;
  paused?: boolean;
  atMs?: number;
}): ClientMessage {
  return {
    type: 'replay_control',
    speed: change.speed,
    paused: change.paused,
    at_ms: change.atMs,
  };
}

/** Where the slider puts a replay: `at` (ms) within its length. */
export function sliderAt(at: number, length: number): number {
  return Math.min(Math.max(0, Math.round(at)), length);
}
