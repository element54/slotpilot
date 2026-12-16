// What every list page keeps (lists loaded, error, notice) and how it
// changes something, and how it fills the form of its editor once the
// list is there.

import { changeThenReload } from './change';
import { noticeOf, type Outcome } from './notice';
import type { EditorForm } from './editorForm.svelte';
import { sameEditor, type Editor } from './menu';

export class ListPage {
  /** Whether the lists came from the service, so a form can be filled. */
  loaded = $state(false);
  /** What went wrong last, shown above the table or the form. */
  error = $state<string | null>(null);
  /** What a change did (e.g. an import), shown until the next change. */
  notice = $state<string | null>(null);
  /** Both as shown (Notice.svelte): the error, else what the change did. */
  readonly message: Outcome | null = $derived(noticeOf(this.error, this.notice));
  readonly #reload: () => Promise<unknown>;
  readonly #failed: (reason: unknown) => string;

  /** `reload` loads the page's lists; `failed` turns an error into its text. */
  constructor(reload: () => Promise<unknown>, failed: (reason: unknown) => string) {
    this.#reload = reload;
    this.#failed = failed;
  }

  /** Runs a change, then loads the lists again, whether it worked or not
   * (by default only loads them). True if the change worked. */
  async change(work: () => Promise<unknown> = async () => {}): Promise<boolean> {
    this.error = null;
    this.notice = null;
    let reloaded = false;
    const outcome = await changeThenReload(
      work,
      async () => {
        await this.#reload();
        reloaded = true;
      },
      this.#failed,
    );
    this.error = outcome.error;
    // Only now, so that what follows the lists being loaded (an editor
    // that names nothing known) may set an error of its own.
    if (reloaded) this.loaded = true;
    return outcome.ok;
  }

  /** Loads the lists again without a change, as when the page shows
   * another part of itself: what is shown stays (e.g. that the editor the
   * address named is unknown), unless loading fails. */
  async refresh(): Promise<void> {
    try {
      await this.#reload();
      this.loaded = true;
    } catch (reason) {
      this.error = this.#failed(reason);
    }
  }
}

/** Fills an editor's form once per editor the address names (another one
 * fills it anew), once the list it comes from is loaded. */
export class EditorFill {
  /** Whether the form is filled for the editor the address names. */
  ready = $state(false);
  #filled: Editor | null = null;
  readonly #form: EditorForm | undefined;
  readonly #unknown: () => void;

  /** `unknown` follows an editor the list does not know (e.g. back to the
   * table with an error); `form`, if given, is clean once filled. */
  constructor(options: { unknown: () => void; form?: EditorForm }) {
    this.#unknown = options.unknown;
    this.#form = options.form;
  }

  /** Called in an `$effect` with the editor shown and whether the list is
   * loaded; `fill` fills the form for it, false if it knows no such
   * thing. */
  follow(shown: Editor | null, loaded: boolean, fill: (editor: Editor) => boolean) {
    if (shown === null) {
      this.#filled = null;
      this.ready = false;
      return;
    }
    if (!loaded || sameEditor(this.#filled, shown)) return;
    this.#filled = shown;
    if (!fill(shown)) {
      this.ready = false;
      this.#unknown();
      return;
    }
    void this.#form?.filled();
    this.ready = true;
  }
}
