// Where a browser goes once the start it gave is accepted: it stays on the
// race page, or shows a race view or a preset. The choice beside the start
// button (AfterStart.svelte) is kept in this browser. The service answers a
// start only when it refuses it, so `StartWatch` finds out from what the
// connection brings whether this browser's start was accepted. See
// docs/development/ui.md, "After the start".

import type { Preset } from './api';
import type { Snapshot } from './protocol';
import { isCountingDown } from './startLights';
import { resolveViewId } from './views/directory';
import { presetUrl, viewPath } from './views/route';

/** Where this browser keeps the choice (`localStorage`). */
export const AFTER_START_KEY = 'after-start';

/** The choice to stay on the race page, the default. */
export const STAY = 'stay';
const VIEW = 'view:';
const PRESET = 'preset:';

/** The choice of the view with id `id`, as kept. */
export const viewChoice = (id: string): string => `${VIEW}${id}`;
/** The choice of the preset with slug `slug`, as kept. */
export const presetChoice = (slug: string): string => `${PRESET}${slug}`;

type Presets = readonly Pick<Preset, 'slug'>[];

/** What a kept choice stands for now: the choice and its address, `null`
 * to stay. A preset or view that is gone, or not known yet, is to stay. */
function resolved(stored: string | null, presets: Presets): { choice: string; url: string } | null {
  if (stored?.startsWith(PRESET)) {
    const slug = stored.slice(PRESET.length);
    const found = presets.some((preset) => preset.slug === slug);
    return found ? { choice: stored, url: presetUrl(slug) } : null;
  }
  if (stored?.startsWith(VIEW)) {
    const id = resolveViewId(stored.slice(VIEW.length));
    return id === null ? null : { choice: viewChoice(id), url: viewPath(id) };
  }
  return null;
}

/** The choice to show for the kept one, among every preset there is. */
export function shownAfterStart(stored: string | null, presets: Presets): string {
  return resolved(stored, presets)?.choice ?? STAY;
}

/** The address to go to after a start; `null`: stay. */
export function afterStartUrl(stored: string | null, presets: Presets): string | null {
  return resolved(stored, presets)?.url ?? null;
}

/** How long an accepted start may take to show; one that shows later is
 * taken for someone else's. */
export const ANSWER_LIMIT_MS = 5_000;
/** How long after a start shows its refusal may still come: when someone
 * else started a moment before, their start shows first. */
export const REFUSAL_LIMIT_MS = 300;

/** What the connection has heard (`Connection`). */
export interface Heard {
  snapshot: Pick<Snapshot, 'state' | 'start_lights'> | null;
  /** Counts the commands of this browser that were refused. */
  refusals: number;
  connected: boolean;
}

/** Whether a start has begun: the start lights count down, or it runs. */
const begun = ({ state, start_lights }: NonNullable<Heard['snapshot']>) =>
  state === 'running' || isCountingDown(start_lights ?? null);

/** Watches for the acceptance of a start given in this browser. */
export class StartWatch {
  #accepted: () => void;
  /** The start waited for: how often it was given (a double click), the
   * refusals before it, and whether a start shows. */
  #waiting: { given: number; refusals: number; begun: boolean } | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** `accepted` is called once for each start given here and accepted. */
  constructor(accepted: () => void) {
    this.#accepted = accepted;
  }

  /** This browser has just sent a start. */
  given(heard: Heard): void {
    if (this.#waiting !== null) {
      this.#waiting.given += 1;
      return;
    }
    if (!heard.connected || heard.snapshot === null || begun(heard.snapshot)) return;
    this.#waiting = { given: 1, refusals: heard.refusals, begun: false };
    this.#timer = setTimeout(() => this.forget(), ANSWER_LIMIT_MS);
  }

  /** The connection heard something. */
  follow({ snapshot, refusals, connected }: Heard): void {
    const waiting = this.#waiting;
    if (waiting === null) return;
    if (!connected || snapshot === null || refusals - waiting.refusals >= waiting.given) {
      this.forget();
    } else if (!begun(snapshot)) {
      // Called off again at once.
      if (waiting.begun) this.forget();
    } else if (!waiting.begun) {
      waiting.begun = true;
      clearTimeout(this.#timer);
      this.#timer = setTimeout(() => {
        // Before it is told: a page the browser's back button brings back
        // as it was must not go there again.
        this.forget();
        this.#accepted();
      }, REFUSAL_LIMIT_MS);
    }
  }

  /** Waits no more. */
  forget(): void {
    clearTimeout(this.#timer);
    this.#waiting = null;
  }
}
