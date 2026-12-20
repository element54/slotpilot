// The name of the next run, part of the setup every browser of race control
// shares: the service keeps it (the snapshot's `next_run_name`) and race
// control's field on the race page sets it with `name_next_run`. A start
// without a name of its own, also from the buttons over a race view, names
// the run it begins with it.

import type { ClientMessage } from './protocol';

/** How long the field waits after the last key before it sends the name. */
export const RUN_NAME_DELAY_MS = 600;

/** The message that makes `text` the name of the next run, trimmed as the
 * service trims it (empty: none); `null` while the service has that name
 * (`shared`) already. */
export function runNameMessage(text: string, shared: string | null): ClientMessage | null {
  const name = text.trim();
  return name === (shared ?? '') ? null : { type: 'name_next_run', name };
}

/** Race control's field of the name of the next run: shows the shared name
 * and sends what is typed once typing pauses or the field is left
 * (`commit`), so other browsers see it. What is typed and not sent yet is
 * never overwritten by the shared name. */
export class RunNameField {
  /** What the field shows. */
  text = $state('');
  /** Typed and not sent yet. */
  private dirty = false;
  /** The shared name last seen; `undefined` before the first. */
  private shared: string | null | undefined = undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private readonly send: (message: ClientMessage) => void,
    private readonly delayMs = RUN_NAME_DELAY_MS,
  ) {}

  /** The service's name of the next run, from a snapshot: shown when it
   * changed, unless something is being typed or the field says it already
   * (only trimmed). */
  follow(shared: string | null): void {
    if (shared === this.shared) return;
    this.shared = shared;
    if (!this.dirty && this.text.trim() !== (shared ?? '')) this.text = shared ?? '';
  }

  /** Race control typed `text`: sent once typing pauses. */
  typed(text: string): void {
    this.text = text;
    this.dirty = true;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.commit(), this.delayMs);
  }

  /** Sends what was typed now, e.g. when the field is left or before a
   * command; nothing if nothing was typed since. */
  commit(): void {
    clearTimeout(this.timer);
    this.timer = undefined;
    if (!this.dirty) return;
    this.dirty = false;
    const message = runNameMessage(this.text, this.shared ?? null);
    if (message) this.send(message);
  }
}
