// The block `status`: the race's state as a badge, as the head of the TV
// big screen shows it (StateBadge.svelte), with what matters most on top:
// a chaos switch that holds the race, the finish once the first driver
// has it, the end.

import { stateKey } from '../meeting';
import type { MessageKey } from '../i18n';
import { isRace, type RaceStatus, type Snapshot } from '../protocol';

/** The look of a state's badge: plain, running (green), paused (yellow)
 * or the finish (a chequered dot). */
export type StatusTone = 'plain' | 'running' | 'paused' | 'finish';

/** The badge of a race's plain state, as the head of the TV big screen
 * shows it. */
export function stateTone(state: RaceStatus): StatusTone {
  return state === 'running' ? 'running' : state === 'paused' ? 'paused' : 'plain';
}

/** What the block shows of `snapshot`: its text and its look. */
export function raceStatus(snapshot: Snapshot): { key: MessageKey; tone: StatusTone } {
  const { state } = snapshot;
  if (snapshot.chaos_switches.length > 0 && state !== 'running') {
    return { key: 'chaos_view.switch_on', tone: 'paused' };
  }
  const finishing =
    state === 'running' &&
    isRace(snapshot.kind) &&
    snapshot.standings.some((standing) => standing.finished && !standing.disqualified);
  if (finishing) return { key: 'blocks.status.finishing', tone: 'finish' };
  if (state === 'over') return { key: 'status.over', tone: 'finish' };
  return { key: stateKey(snapshot), tone: stateTone(state) };
}
