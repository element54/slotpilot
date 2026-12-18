// Printing in light: paper is white, so every page prints in the light
// colour scheme, whatever the screen shows. `main.ts` installs this once
// for every page before it mounts; no component handles printing itself
// (print.test.ts checks). The theme of an area never prints either: its
// style applies to the screen only (`writeStyle`, appearance/state.svelte.ts).
// See docs/development/ui.md, "Printing".

/** The window whose print events count. */
export type PrintWindow = Pick<EventTarget, 'addEventListener'>;
/** The document whose `<html>` names the colour scheme (`data-theme`). */
export type PrintDocument = { documentElement: { dataset: DOMStringMap } };

const installed = new WeakSet<PrintWindow>();

/** Prints `doc` in the light colour scheme: at `beforeprint` its
 * `data-theme` becomes `light`, at `afterprint` it is what it was before
 * again (none, if none was set). Installing it twice for the same window
 * acts once. */
export function printInLight(win: PrintWindow, doc: PrintDocument): void {
  if (installed.has(win)) return;
  installed.add(win);
  const dataset = doc.documentElement.dataset;
  /** The scheme before printing: `null` while not printing, `undefined`
   * when none was set. */
  let screen: string | undefined | null = null;
  win.addEventListener('beforeprint', () => {
    if (screen === null) screen = dataset.theme;
    dataset.theme = 'light';
  });
  win.addEventListener('afterprint', () => {
    if (screen === null) return;
    if (screen === undefined) delete dataset.theme;
    else dataset.theme = screen;
    screen = null;
  });
}
