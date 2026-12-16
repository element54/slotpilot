// Asking the service again and again: every page that polls uses this.
import { untrack } from 'svelte';

/** What `poll` needs of the browser's document. */
export interface Page {
  readonly hidden: boolean;
  addEventListener(type: 'visibilitychange', listener: () => void): void;
  removeEventListener(type: 'visibilitychange', listener: () => void): void;
}

interface PollOptions {
  /** Ask at once, not only after the first interval; default true. */
  immediately?: boolean;
  /** Go on while the browser tab is hidden, e.g. to keep a test alive
   * that ends when no page asks; default false. */
  whileHidden?: boolean;
  /** For tests; the browser's document by default. */
  page?: Page;
}

/** Calls `work` every `everyMs`, never while its last call still runs.
 * While the tab is hidden it rests, and asks at once when it shows again.
 * Returns the function that stops it, so `$effect(() => poll(…))`
 * stops with the component. */
export function poll(
  work: () => unknown,
  everyMs: number,
  { immediately = true, whileHidden = false, page = document }: PollOptions = {},
): () => void {
  let busy = false;
  let stopped = false;

  function ask() {
    if (stopped || busy || (!whileHidden && page.hidden)) return;
    busy = true;
    let result: unknown;
    try {
      // Started inside an `$effect`: what the work reads is no dependency.
      result = untrack(work);
    } catch (error) {
      busy = false;
      throw error;
    }
    void Promise.resolve(result)
      .catch(() => {
        // The work shows its own errors.
      })
      .finally(() => (busy = false));
  }

  function onVisibility() {
    if (!page.hidden) ask();
  }

  const timer = setInterval(ask, everyMs);
  if (!whileHidden) page.addEventListener('visibilitychange', onVisibility);
  if (immediately) ask();
  return () => {
    stopped = true;
    clearInterval(timer);
    if (!whileHidden) page.removeEventListener('visibilitychange', onVisibility);
  };
}

/** `work` made to run one call at a time: a call while it runs makes it
 * run once more afterwards, however many calls came meanwhile, so that
 * answers asked for from the same point never overlap. Each call's promise
 * settles with the first run that began after it. */
export function inTurn(work: () => Promise<void>): () => Promise<void> {
  let running: Promise<void> | null = null;
  let waiting: Promise<void> | null = null;

  function run(): Promise<void> {
    const done = work().finally(() => {
      if (running === done) running = null;
    });
    running = done;
    return done;
  }

  return () => {
    if (running === null) return run();
    waiting ??= running
      .catch(() => {
        // The run before shows its own error.
      })
      .then(() => {
        waiting = null;
        return run();
      });
    return waiting;
  };
}
