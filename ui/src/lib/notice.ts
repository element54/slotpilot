// The result of something the user did (saved, deleted, failed), shown by
// Notice.svelte: a success goes after a few seconds, an error stays until
// the next action replaces or clears it.

export interface Outcome {
  text: string;
  /** It worked (`.success`); otherwise it failed (`.error`). */
  ok: boolean;
}

/** How long a success is shown. */
export const SUCCESS_SHOWN_MS = 4_000;

/** It worked. */
export function ok(text: string): Outcome {
  return { text, ok: true };
}

/** It failed. */
export function fail(text: string): Outcome {
  return { text, ok: false };
}

/** How long `notice` is shown; `null`: until the next one. */
export function shownFor(notice: Outcome): number | null {
  return notice.ok ? SUCCESS_SHOWN_MS : null;
}

/** Calls `expire` once `notice` has been shown long enough; the returned
 * function cancels that (an `$effect`'s cleanup, as the next notice comes). */
export function expireLater(notice: Outcome | null, expire: () => void): () => void {
  const ms = notice === null ? null : shownFor(notice);
  if (ms === null) return () => {};
  const timer = setTimeout(expire, ms);
  return () => clearTimeout(timer);
}

/** The notice of a list page (lib/listPage.svelte.ts): its error, else
 * what its last change did. */
export function noticeOf(error: string | null, done: string | null): Outcome | null {
  if (error !== null) return fail(error);
  if (done !== null) return ok(done);
  return null;
}
