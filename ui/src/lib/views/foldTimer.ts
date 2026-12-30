// Folds race control's buttons over a race view again once nobody has used
// them for a while (ViewCommands.svelte).

/** How long they stay out after the last use, in milliseconds. */
export const FOLD_AFTER_MS = 8_000;

/** How often it looks. */
const STEP_MS = 250;

/** Counts from the last use, and not at all while `held` says that they are
 * in use otherwise: a question or a menu is open, or the keyboard is in
 * them. After that the time begins anew. */
export class FoldTimer {
  #fold: () => void;
  #held: () => boolean;
  #idle = 0;
  #timer: ReturnType<typeof setInterval> | undefined;

  constructor(fold: () => void, held: () => boolean) {
    this.#fold = fold;
    this.#held = held;
  }

  /** They came out: begins to count. */
  start(): void {
    this.stop();
    this.#idle = 0;
    this.#timer = setInterval(() => {
      this.#idle = this.#held() ? 0 : this.#idle + STEP_MS;
      if (this.#idle < FOLD_AFTER_MS) return;
      this.stop();
      this.#fold();
    }, STEP_MS);
  }

  /** They were used: the time begins anew. */
  use(): void {
    this.#idle = 0;
  }

  stop(): void {
    clearInterval(this.#timer);
  }
}
