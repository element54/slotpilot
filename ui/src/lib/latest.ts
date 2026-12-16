// Asking the service again before the last answer came: only the answer
// to the latest request counts, as an older one may be out of date.

/** Numbers requests so that only the latest one's answer is taken. */
export class Latest {
  #current = 0;

  /** Begins a request; what it returns tells whether that request is
   * still the latest when its answer comes. */
  begin(): () => boolean {
    const mine = ++this.#current;
    return () => mine === this.#current;
  }

  /** Puts every request begun so far out of date, e.g. when their answers
   * are no longer wanted. */
  drop() {
    this.#current++;
  }
}
