// The block `laps`: the lap counter, the laps of the leader and, in a race
// over laps, the laps to drive (as the race clock counts them,
// lib/views/clock.ts); or, set so, the laps still to go.

import type { FormDescription, FormValues } from '../form/described';
import type { MessageKey } from '../i18n';
import type { Snapshot } from '../protocol';
import { raceClock } from '../views/clock';
import { isOn, switchSetting } from './settings';

/** The counter's own settings: its caption, and laps to go in place of
 * laps driven (off). */
export const lapsSettings: FormDescription = [
  switchSetting('caption', 'blocks.laps.caption'),
  switchSetting('to_go', 'blocks.laps.to_go', false),
];

/** What the counter shows. */
export interface LapCount {
  /** What it counts, `null` when the caption is off. */
  caption: MessageKey | null;
  laps: number;
  /** The laps to drive after the count, `null` for none. */
  total: number | null;
}

/** The lap counter of `snapshot` with the settings `options`. Laps to go
 * need a race over laps; any other run counts the laps driven. */
export function lapCount(snapshot: Snapshot, options: Readonly<FormValues>): LapCount {
  const ofRace = raceClock(snapshot).laps;
  const leader = ofRace?.lap ?? Math.max(0, ...snapshot.standings.map((standing) => standing.laps));
  const caption = isOn(options, 'caption');
  if (ofRace !== null && isOn(options, 'to_go', false)) {
    return {
      caption: caption ? 'blocks.laps.to_go_caption' : null,
      laps: Math.max(0, ofRace.total - ofRace.lap),
      total: null,
    };
  }
  return { caption: caption ? 'view.lap' : null, laps: leader, total: ofRace?.total ?? null };
}
