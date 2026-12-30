// The presets the side menu lists under the displays: those marked "show in
// the menu" (`in_menu`), sorted by name as the preset list is. A page with
// the menu (App.svelte, ViewPage.svelte) passes each status's
// `presets_revision` to `follow`, which loads `GET /api/presets` again when
// it differs, so the menu shows a preset marked, renamed or deleted in
// another browser. The view chooser puts in the presets it loaded after
// each change it made itself (`put`). The race page offers all of them for
// what shows after the start (AfterStart.svelte). See
// docs/development/ui.md, "Presets in the menu".

import { untrack } from 'svelte';
import { Api, type Preset } from './api';

export type LoadPresets = () => Promise<Preset[]>;

/** The presets of `all` marked for the menu, by name ignoring case, then
 * by slug, as the service lists them. */
export function presetsForMenu(all: readonly Preset[]): Preset[] {
  const key = (preset: Preset) => preset.name.toLowerCase();
  return all
    .filter((preset) => preset.in_menu)
    .sort((a, b) => {
      const [x, y] = [key(a), key(b)];
      if (x !== y) return x < y ? -1 : 1;
      return a.slug < b.slug ? -1 : a.slug > b.slug ? 1 : 0;
    });
}

export class MenuPresetsState {
  /** Every preset, as the service lists them; none until the first load
   * has come. */
  all = $state.raw<readonly Preset[]>([]);
  /** Whether they have come: until then none are known, not none saved. */
  loaded = $state(false);
  /** Those the menu shows. */
  shown = $derived(presetsForMenu(this.all));

  #load: LoadPresets;
  /** The revision of the status a load was started for. */
  #asked: number | null = null;
  #started = 0;
  #applied = 0;

  constructor(load: LoadPresets) {
    this.#load = load;
  }

  /** Puts in every preset, as loaded, unless something later has been
   * put in already. */
  #apply(order: number, all: readonly Preset[]) {
    if (order <= this.#applied) return;
    this.#applied = order;
    this.all = all;
    this.loaded = true;
  }

  /** Every preset, as a page loaded them after changing one: the menu
   * shows them at once. */
  put(all: readonly Preset[]): void {
    this.#started += 1;
    this.#apply(this.#started, all);
  }

  /** Follows the status's `presets_revision`: loads the presets again when
   * it differs from the one loaded last, also when it is smaller (the
   * service started again); once per revision while that load is on its
   * way, and again after one that failed, which leaves the menu as it
   * was. */
  follow(revision: number | null | undefined): void {
    untrack(() => {
      if (revision == null || revision === this.#asked) return;
      this.#asked = revision;
      this.#started += 1;
      const order = this.#started;
      this.#load().then(
        (all) => this.#apply(order, all),
        () => {
          if (this.#asked === revision) this.#asked = null;
        },
      );
    });
  }
}

/** The presets of this page's menu, loaded from the service. */
export const menuPresets = new MenuPresetsState(() => new Api().presets());
