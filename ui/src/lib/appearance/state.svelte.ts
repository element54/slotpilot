// The look the pages show: the theme of each area as the service says
// (`GET /api/appearance`), written into the page as one `<style>` per area
// (`appearance-display`, `appearance-interface`), with the logos for
// `Logo.svelte` and the revision it belongs to.
//
// `main.ts` starts the load before any page mounts and waits for it at
// most `DEADLINE_MS`, so the first frame has the theme and a slow or
// failing service still opens the page, in the standard. App.svelte and
// ViewPage.svelte pass each status's revision to `follow`, which loads the
// look again when it differs. See docs/development/extensions.md.

import { untrack } from 'svelte';
import { Api, type Appearance, type Theme } from '../api';
import type { Area } from '../designValues';
import type { ColorScheme } from '../theme';
import { appearanceCss, themeLogo } from './css';

/** How long a page waits for its look before it opens without. */
export const DEADLINE_MS = 2000;

export type LoadAppearance = () => Promise<Appearance>;
/** Puts the CSS of an area into the page, in place of the area's last. */
export type WriteStyle = (area: Area, css: string) => void;

const areas: readonly Area[] = ['display', 'interface'];

/** Writes the CSS of `area` into `<style id="appearance-<area>">` in the
 * document's head, made at the first write. */
export function writeStyle(area: Area, css: string): void {
  const id = `appearance-${area}`;
  let style = document.getElementById(id);
  if (style === null) {
    style = document.createElement('style');
    style.id = id;
    document.head.append(style);
  }
  style.textContent = css;
}

/** The area `<html>` names for this page (look.ts sets it before the
 * page mounts and never changes it). */
export function pageArea(): Area {
  return document.documentElement.dataset.area === 'display' ? 'display' : 'interface';
}

export class AppearanceState {
  /** The theme each area shows; `null`: the standard. */
  themes = $state<Record<Area, Theme | null>>({ display: null, interface: null });
  /** The revision of the look shown; `null` until one is loaded. */
  revision = $state<number | null>(null);

  #load: LoadAppearance;
  #write: WriteStyle;
  #origin: () => string;
  /** The revision of the status a load was started for. */
  #asked: number | null = null;
  #started = 0;
  #applied = 0;

  constructor(load: LoadAppearance, write: WriteStyle = writeStyle, origin?: string) {
    this.#load = load;
    this.#write = write;
    this.#origin = () => origin ?? window.location.origin;
  }

  /** Shows `appearance`: each area's CSS, its logos and revision. */
  apply(appearance: Appearance): void {
    for (const area of areas) {
      this.#write(area, appearanceCss(appearance[area], area, this.#origin()));
    }
    this.themes = { display: appearance.display, interface: appearance.interface };
    this.revision = appearance.revision;
  }

  /** Loads the look and shows it, unless a later load has been shown
   * already; whether it came. What fails leaves the look as it is. */
  async load(): Promise<boolean> {
    this.#started += 1;
    const load = this.#started;
    try {
      const appearance = await this.#load();
      if (load > this.#applied) {
        this.#applied = load;
        this.apply(appearance);
      }
      return true;
    } catch {
      return false;
    }
  }

  /** The first load, before the page mounts: done when the look is
   * shown, or when it failed or `deadline` ms have passed, the page then
   * opening in the standard. An answer after that is shown when it comes,
   * as a change would be. Never fails. */
  start(deadline = DEADLINE_MS): Promise<void> {
    return new Promise((resolve) => {
      const timer = setTimeout(resolve, deadline);
      void this.load().then(() => {
        clearTimeout(timer);
        resolve();
      });
    });
  }

  /** Follows the revision of the status: loads the look again when it
   * differs from the one shown, also when it is smaller (the service
   * started again), once per revision while that load is on its way and
   * again after one that failed. */
  follow(revision: number | null | undefined): void {
    untrack(() => {
      if (revision == null || revision === this.revision || revision === this.#asked) return;
      this.#asked = revision;
      void this.load().then((loaded) => {
        if (!loaded && this.#asked === revision) this.#asked = null;
      });
    });
  }

  /** The logo of `area`'s theme for `scheme`; `null`: SlotPilot's. */
  logo(area: Area, scheme: ColorScheme): string | null {
    return themeLogo(this.themes[area], scheme, this.#origin());
  }

  /** The name of `area`'s theme; `null` for the standard. */
  name(area: Area): string | null {
    return this.themes[area]?.name ?? null;
  }
}

/** The look of this page, loaded from the service. */
export const appearance = new AppearanceState(() => new Api().appearance());
