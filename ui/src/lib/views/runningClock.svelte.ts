// The race clock running on between the snapshots (runningClock.ts) as
// Svelte state, for a component that shows it.

import { untrack } from 'svelte';
import type { Snapshot } from '../protocol';
import { ClockDisplay, clockReading } from './runningClock';
import type { ViewReplay } from './viewApi';

/** The race clock to show now, in ms: in place of `snapshot.elapsed_ms`
 * wherever the race clock is written. It changes with each tenth, so only
 * what reads it is drawn anew. `snapshot` gives the race shown, `null`
 * while the component shows no clock; `replay` how the replay plays, if
 * one is shown. To be called while a component is made. */
export function runningClock(
  snapshot: () => Snapshot | null,
  replay: () => ViewReplay | null | undefined = () => null,
): { readonly elapsedMs: number } {
  let elapsedMs = $state(untrack(() => snapshot()?.elapsed_ms ?? 0));
  const display = new ClockDisplay((ms) => (elapsedMs = ms));
  // Before the page is drawn, so that the clock and the rest of a snapshot
  // change together.
  $effect.pre(() => {
    const shown = snapshot();
    const reading = shown === null ? null : clockReading(shown, replay() ?? null);
    untrack(() => display.take(reading));
  });
  $effect(() => () => display.stop());
  return {
    get elapsedMs() {
      return elapsedMs;
    },
  };
}
