// The look the pages show: the theme of each area as the service says
// (`GET /api/appearance`), written into the page as one `<style>` per area
// (`appearance-display`, `appearance-interface`, for the screen only, so a
// theme never prints), with the logos for `Logo.svelte` and the revision
// it belongs to.
//
// `main.ts` starts the load before any page mounts and waits for it at
// most `DEADLINE_MS`, so the first frame has the theme and a slow or
// failing service still opens the page, in the standard. App.svelte and
// ViewPage.svelte pass each status's revision to `follow`, which loads the
// look again when it differs.
//
// A race view whose link or preset names a theme of its own (`theme=<id>`)
// shows that one in the display in place of the installation's
// (`showOwnTheme`): `main.ts` and `PresetView.svelte` load it before the
// view mounts, with the same deadline. It replaces only the display's
// style, a change of the installation's choice leaves it, and a new
// revision loads it again too. One that is missing or has a problem shows
// the installation's.
//
// A page in a preview's frame shows the theme the page around it sends
// (`showPreview`, lib/preview.ts), also a draft not saved yet; no later
// load replaces it. See docs/development/extensions.md.

import { untrack } from 'svelte';
import { Api, ApiError, type Appearance, type Theme } from '../api';
import type { Area } from '../designValues';
import type { ColorScheme } from '../theme';
import { appearanceCss, themeLogo } from './css';

/** How long a page waits for its look before it opens without. */
export const DEADLINE_MS = 2000;

export type LoadAppearance = () => Promise<Appearance>;
/** Loads the theme `id` as `GET /api/themes/<id>` gives it. */
export type LoadTheme = (id: string) => Promise<Theme>;
/** Puts the CSS of an area into the page, in place of the area's last. */
export type WriteStyle = (area: Area, css: string) => void;

const areas: readonly Area[] = ['display', 'interface'];

/** The part of a document `writeStyle` uses. */
export type StyleDocument = Pick<Document, 'getElementById' | 'createElement' | 'head'>;

/** Writes the CSS of `area` into `<style id="appearance-<area>"
 * media="screen">` in the head of `doc` (the page's), made at the first
 * write. A theme is for the screen only: printouts show the standard look
 * (docs/development/ui.md, "Printing"). */
export function writeStyle(area: Area, css: string, doc: StyleDocument = document): void {
  const id = `appearance-${area}`;
  let style = doc.getElementById(id);
  if (style === null) {
    style = doc.createElement('style');
    style.id = id;
    doc.head.append(style);
  }
  style.setAttribute('media', 'screen');
  style.textContent = css;
}

/** The id of the standard, which a link or preset may choose as the
 * display's own theme. */
export const STANDARD_THEME = 'standard';

/** Whether the service said that there is no theme `id` or that it cannot
 * be used, rather than not answering. */
const themeRefused = (error: unknown) =>
  error instanceof ApiError && (error.code === 'unknown_theme' || error.code === 'theme_unusable');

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
  /** How many themes a preview was sent, so what reads the theme's
   * colours (the rain) reads them again for each. */
  previews = $state(0);

  #load: LoadAppearance;
  #loadTheme: LoadTheme;
  #write: WriteStyle;
  #origin: () => string;
  /** The revision of the status a load was started for. */
  #asked: number | null = null;
  #started = 0;
  #applied = 0;
  /** The installation's display theme, as last loaded. */
  #installed: Theme | null = null;
  /** The id of the display's own theme, from its link or preset; `null`:
   * none, the installation's applies. */
  #ownId: string | null = null;
  /** The display's own theme as shown: `null` the standard; `undefined`
   * while it is not shown (not loaded yet, missing or with a problem). */
  #own: Theme | null | undefined = undefined;
  #ownStarted = 0;
  #ownApplied = 0;
  /** The areas that show a theme sent to a preview's frame. */
  #preview = new Set<Area>();

  constructor(
    load: LoadAppearance,
    write: WriteStyle = writeStyle,
    origin?: string,
    loadTheme: LoadTheme = (id) => new Api().theme(id),
  ) {
    this.#load = load;
    this.#loadTheme = loadTheme;
    this.#write = write;
    this.#origin = () => origin ?? window.location.origin;
  }

  /** Shows `appearance`: each area's CSS, its logos and revision; the
   * display keeps its own theme, if it shows one. */
  apply(appearance: Appearance): void {
    this.#installed = appearance.display;
    this.#show('interface', appearance.interface);
    if (this.#own === undefined) this.#show('display', appearance.display);
    this.revision = appearance.revision;
  }

  /** Shows `theme` in `area`, unless a preview's theme shows there. */
  #show(area: Area, theme: Theme | null): void {
    if (this.#preview.has(area)) return;
    this.#write(area, appearanceCss(theme, area, this.#origin()));
    this.themes = { ...this.themes, [area]: theme };
  }

  /** Shows `theme` in the display, its own (`undefined`: the
   * installation's again). */
  #showDisplay(theme: Theme | null | undefined): void {
    this.#own = theme;
    this.#show('display', theme === undefined ? this.#installed : theme);
  }

  /** Shows `theme` in `area` as a preview's frame was sent it (`null`:
   * the standard), in place of whatever the area showed; no later load
   * of the look or of a view's own theme replaces it. */
  showPreview(area: Area, theme: Theme | null): void {
    this.#preview.delete(area);
    this.#show(area, theme);
    this.#preview.add(area);
    this.previews += 1;
  }

  /** Loads the display's own theme and shows it, unless a later load has
   * been shown already; whether the service answered. A theme that is
   * missing or has a problem gives the installation's, with a note in the
   * console; without an answer, the display stays as it is. */
  async #loadOwn(): Promise<boolean> {
    const id = this.#ownId;
    if (id === null || id === STANDARD_THEME) return true;
    this.#ownStarted += 1;
    const load = this.#ownStarted;
    const current = () => load > this.#ownApplied && id === this.#ownId;
    try {
      const theme = await this.#loadTheme(id);
      if (current()) {
        this.#ownApplied = load;
        this.#showDisplay(theme);
      }
      return true;
    } catch (error) {
      if (!themeRefused(error)) return false;
      if (current()) {
        this.#ownApplied = load;
        console.info(
          `The theme "${id}" is missing or cannot be used; the display shows the installation's.`,
        );
        this.#showDisplay(undefined);
      }
      return true;
    }
  }

  /** Shows the theme `id` in the display in place of the installation's:
   * a race view's own, from its link or preset (`standard` for the
   * standard, `null` for none). Done when it is shown or has failed, or
   * after `deadline` ms; an answer after that is shown when it comes. The
   * same id again changes nothing. Never fails. */
  showOwnTheme(id: string | null, deadline = DEADLINE_MS): Promise<void> {
    if (id === this.#ownId) return Promise.resolve();
    this.#ownId = id;
    this.#ownStarted += 1;
    this.#ownApplied = this.#ownStarted;
    if (id === null || id === STANDARD_THEME) {
      this.#showDisplay(id === null ? undefined : null);
      return Promise.resolve();
    }
    return new Promise((resolve) => {
      const timer = setTimeout(resolve, deadline);
      void this.#loadOwn().then(() => {
        clearTimeout(timer);
        resolve();
      });
    });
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
   * started again), and the display's own theme with it; once per
   * revision while that load is on its way and again after one that
   * failed. */
  follow(revision: number | null | undefined): void {
    untrack(() => {
      if (revision == null || revision === this.revision || revision === this.#asked) return;
      this.#asked = revision;
      void Promise.all([this.load(), this.#loadOwn()]).then((loaded) => {
        if (!loaded.every(Boolean) && this.#asked === revision) this.#asked = null;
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
