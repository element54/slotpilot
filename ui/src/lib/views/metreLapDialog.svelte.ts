// When a race view opens the dialog for the metre laps (MetreLapDialog.svelte)
// by itself. "Later" keeps it closed for this heat on this display, also
// after a reload; a button of race control's opens it again.

/** Where the display keeps for which heat "Later" was chosen. */
const LATER_KEY = 'metre-laps.later';

export class MetreLapPrompt {
  /** Whether the dialog is open. */
  open = $state(false);
  #storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
  #heat: string | null = null;
  #later: string | null;

  constructor(storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>) {
    this.#storage = storage;
    this.#later = storage.getItem(LATER_KEY);
  }

  /** The metre laps of `heat` are asked for now, or none are (`null`); while
   * another dialog is open (`waits`) this one does not open over it. Closed
   * as soon as they are in, whoever entered them. */
  follow(heat: string | null, waits: boolean): void {
    this.#heat = heat;
    if (heat === null) this.open = false;
    else if (!waits && this.#later !== heat) this.open = true;
  }

  /** The race goes on without this display's dialog: what "Later" said is
   * done with, also where the same heat is driven again. */
  settled(): void {
    if (this.#later !== null) this.#storage.removeItem(LATER_KEY);
    this.#later = null;
  }

  later(): void {
    this.open = false;
    if (this.#heat === null) return;
    this.#later = this.#heat;
    this.#storage.setItem(LATER_KEY, this.#heat);
  }

  /** Race control opens it again. */
  reopen(): void {
    this.settled();
    this.open = this.#heat !== null;
  }
}
