// The drivers, teams and cars a form chooses from, and the guests it enters
// by name: what setup, a practice under way and the forms of a series and
// of a race day share.

import type { Api } from './api';
import { askNamesake } from './confirm';
import type { Roster } from './field';
import { enterGuest, namesakesOf } from './guests';
import type { Translate } from './i18n';
import { Latest } from './latest';

export class RosterChoice {
  /** `null` until it is loaded, and for who may not choose (`follow`). */
  roster = $state<Roster | null>(null);
  /** Why it could not be loaded, or the last guest not be entered. */
  error = $state<string | null>(null);
  readonly #api: Pick<Api, 'drivers' | 'teams' | 'cars' | 'createDriver'>;
  readonly #t: Translate;
  readonly #failed: (reason: unknown) => string;
  /** An answer to an earlier request may be out of date. */
  readonly #requests = new Latest();
  /** The names are entered one after the other, so that one typed twice
   * finds the guest made the first time. */
  #entering: Promise<unknown> = Promise.resolve();

  constructor(
    api: Pick<Api, 'drivers' | 'teams' | 'cars' | 'createDriver'>,
    t: Translate,
    failed: (reason: unknown) => string,
  ) {
    this.#api = api;
    this.#t = t;
    this.#failed = failed;
  }

  async load(): Promise<void> {
    const current = this.#requests.begin();
    try {
      const [drivers, teams, cars] = await Promise.all([
        this.#api.drivers(),
        this.#api.teams(),
        this.#api.cars(),
      ]);
      if (!current()) return;
      this.roster = { drivers, teams, cars };
      this.error = null;
    } catch (reason) {
      if (current()) this.error = this.#failed(reason);
    }
  }

  /** Keeps it loaded while `wanted`, as for a page that shows who drives and
   * who may choose, and loads it anew with every `revision` of the lists,
   * also one made in another browser. Called while a component is set up,
   * which it follows. Where loading fails there is nothing to choose from,
   * and the rows go on telling who drives. */
  follow(wanted: () => boolean, revision: () => unknown): void {
    $effect(() => {
      void revision();
      if (!wanted()) {
        this.roster = null;
        this.error = null;
        return;
      }
      void this.load();
      return () => this.#requests.drop();
    });
  }

  /** Makes a guest of `name`, or finds the driver meant, and answers the
   * id; `null` if it came to nothing. `taken` are in the list already. */
  readonly enter = (name: string, taken: readonly number[]): Promise<number | null> => {
    const entered = this.#entering.then(async () => {
      this.error = null;
      try {
        const found = await enterGuest(name, this.#api, (drivers) =>
          askNamesake(this.#t, name.trim(), namesakesOf(name, drivers, taken, this.#t)),
        );
        if (found === null) return null;
        // In the lists at once.
        if (this.roster) this.roster = { ...this.roster, drivers: found.drivers };
        return found.driver.id;
      } catch (reason) {
        this.error = this.#failed(reason);
        return null;
      }
    });
    this.#entering = entered;
    return entered;
  };
}
