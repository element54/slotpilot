// The views of packages a page knows: the layouts and plugins that are on
// and usable, as the service gives them (`GET /api/views`), put into the
// directory of the views and, for the blocks of plugins, of the blocks
// (`registerPackageEntries`), with the revision they belong to.
//
// `main.ts` starts the load before any page mounts and waits for it at
// most `PACKAGES_DEADLINE_MS`, beside the look, so that a link or preset
// naming a layout opens it at once. Until the first load has come, the
// page does not know them (`loaded`): a link or preset naming a view not
// known stays pending and waits (route.ts, `resolvePending`). App.svelte
// and ViewPage.svelte pass each status's `views_revision` to `follow`,
// which loads them again when it differs, so a display shows a changed
// layout, and one switched off or deleted is gone; a load that fails (or
// gives another revision) is tried again every `PACKAGES_RETRY_MS`, so a
// display waiting for a layout does not wait for the next status. See
// docs/development/views.md, "Entries of packages" and "Waiting for
// packages".

import { untrack } from 'svelte';
import { Api, type ViewPackages } from '../api';
import { registerPackageEntries } from './directory';

/** How long a page waits for the views of packages before it opens
 * without them. */
export const PACKAGES_DEADLINE_MS = 2000;

/** How long after a load that failed, or gave another revision than the
 * status, the views of packages are loaded again. */
export const PACKAGES_RETRY_MS = 5000;

export type LoadPackages = () => Promise<ViewPackages>;
/** Puts the views of packages into the directory. */
export type RegisterPackages = (packages: ViewPackages) => void;

export class ViewPackagesState {
  /** The revision of the views of packages in the directory; `null` until
   * the first load has come. */
  revision = $state<number | null>(null);

  #load: LoadPackages;
  #register: RegisterPackages;
  /** The revision of the status a load was started for. */
  #asked: number | null = null;
  /** The status's revision given last. */
  #wanted: number | null = null;
  /** The next try after a load that failed. */
  #retry: ReturnType<typeof setTimeout> | undefined;
  #started = 0;
  #applied = 0;

  constructor(load: LoadPackages, register: RegisterPackages = registerPackageEntries) {
    this.#load = load;
    this.#register = register;
  }

  /** Whether the directory has the views of packages: a load has come. */
  get loaded(): boolean {
    return this.revision !== null;
  }

  /** Loads the views of packages and puts them into the directory, unless
   * a later load has been applied already; whether they came. What fails
   * leaves the directory as it is. */
  async load(): Promise<boolean> {
    this.#started += 1;
    const load = this.#started;
    try {
      const packages = await this.#load();
      if (load > this.#applied) {
        this.#applied = load;
        this.#register(packages);
        this.revision = packages.revision;
      }
      return true;
    } catch {
      return false;
    }
  }

  /** The first load, before the page mounts: done when the views are in
   * the directory, or when the load failed or `deadline` ms have passed.
   * An answer after that is applied when it comes. Never fails. */
  start(deadline = PACKAGES_DEADLINE_MS): Promise<void> {
    return new Promise((resolve) => {
      const timer = setTimeout(resolve, deadline);
      void this.load().then(() => {
        clearTimeout(timer);
        resolve();
      });
    });
  }

  /** Follows the status's `views_revision`: loads the views again when it
   * differs from the one in the directory, also when it is smaller (the
   * service started again); once per revision while that load is on its
   * way, and again after one that failed or gave another revision: at once
   * for the next status, else after `PACKAGES_RETRY_MS`, for the status's
   * newest revision, until it is in the directory. */
  follow(revision: number | null | undefined): void {
    untrack(() => {
      if (revision == null) return;
      this.#wanted = revision;
      if (revision === this.revision || revision === this.#asked) return;
      this.#ask(revision);
    });
  }

  #ask(revision: number): void {
    clearTimeout(this.#retry);
    this.#retry = undefined;
    this.#asked = revision;
    void this.load().then(() => {
      if (this.#asked !== revision || this.revision === revision) return;
      this.#asked = null;
      this.#retry = setTimeout(() => {
        this.#retry = undefined;
        const wanted = this.#wanted;
        if (wanted !== null && wanted !== this.revision && wanted !== this.#asked) {
          this.#ask(wanted);
        }
      }, PACKAGES_RETRY_MS);
    });
  }
}

/** The views of packages of this page, loaded from the service. */
export const viewPackages = new ViewPackagesState(() => new Api().viewPackages());
