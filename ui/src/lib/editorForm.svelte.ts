// The state of an editor's form that the frame (EditorPanel.svelte) needs:
// whether it holds changes not saved yet, and whether it is being saved.

import { tick, untrack } from 'svelte';

/** What the form holds, to compare with what was loaded or last saved
 * (files compare by the address the form keeps for them). */
function snapshotOf(read: () => unknown): string {
  // Not a dependency of the effect that asks (e.g. the one filling it).
  return untrack(() => JSON.stringify(read()) ?? '');
}

export class EditorForm {
  /** Whether a save is under way; the frame takes no second one meanwhile. */
  saving = $state(false);
  readonly #read: () => unknown;
  #baseline: string;
  /** Leaving was confirmed: the changes are given up. */
  #given = false;

  /** `read` gives what the form holds, reading its state. */
  constructor(read: () => unknown) {
    this.#read = read;
    this.#baseline = snapshotOf(read);
  }

  /** What the form holds now is what is stored (filled or saved). */
  clean() {
    this.#baseline = snapshotOf(this.#read);
    this.#given = false;
  }

  /** The form was filled anew: clean now and once its fields settled (a
   * field may tidy the value it was given). */
  filled(): Promise<void> {
    this.clean();
    return tick().then(() => this.clean());
  }

  /** Whether the form differs from what was loaded or last saved. */
  get dirty(): boolean {
    return !this.#given && snapshotOf(this.#read) !== this.#baseline;
  }

  /** Leaving was confirmed: ask no more until it is filled again. */
  giveUp() {
    this.#given = true;
  }

  /** Runs `work` unless a save is under way; clean again if it says it
   * saved. True if it did. */
  async save(work: () => Promise<boolean> | boolean): Promise<boolean> {
    if (this.saving) return false;
    this.saving = true;
    let saved = false;
    try {
      saved = await work();
    } finally {
      this.saving = false;
    }
    if (saved) this.clean();
    return saved;
  }
}
