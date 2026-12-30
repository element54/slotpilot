// The drivers, teams and cars a form chooses from, and the guests it enters
// by name: what the forms of a series and of a race day share.

import type { Api } from './api';
import { askNamesake } from './confirm';
import type { Roster } from './field';
import { enterGuest, namesakesOf } from './guests';
import type { Translate } from './i18n';

export class RosterChoice {
  /** `null` until it is loaded. */
  roster = $state<Roster | null>(null);
  /** Why it could not be loaded, or the last guest not be entered. */
  error = $state<string | null>(null);
  readonly #api: Pick<Api, 'drivers' | 'teams' | 'cars' | 'createDriver'>;
  readonly #t: Translate;
  readonly #failed: (reason: unknown) => string;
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
    try {
      const [drivers, teams, cars] = await Promise.all([
        this.#api.drivers(),
        this.#api.teams(),
        this.#api.cars(),
      ]);
      this.roster = { drivers, teams, cars };
      this.error = null;
    } catch (reason) {
      this.error = this.#failed(reason);
    }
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
