// @ts-check
// What the view and the block of this example share. Relative imports
// such as this one load from the same version of the plugin's files.

/** @import { Snapshot, Standing, ViewApi } from 'slotpilot-plugin' */

/**
 * A new element of the target's document (the page's own, or that of a
 * preview's frame), with a class and maybe a text.
 * @param {HTMLElement} target
 * @param {string} tag
 * @param {string} className
 * @param {string} [text]
 * @returns {HTMLElement}
 */
export function element(target, tag, className, text) {
  const made = target.ownerDocument.createElement(tag);
  made.className = className;
  if (text !== undefined) made.textContent = text;
  return made;
}

/**
 * The plugin's stylesheet, loaded from the plugin's own files: its
 * address is beside this module's.
 * @param {HTMLElement} target
 * @returns {HTMLElement}
 */
export function stylesheet(target) {
  const link = target.ownerDocument.createElement('link');
  link.setAttribute('rel', 'stylesheet');
  link.setAttribute('href', new URL('./board.css', import.meta.url).href);
  return link;
}

/**
 * The standings of the lanes the view shows, in the order of the race.
 * @param {Snapshot} snapshot
 * @param {readonly number[]} shown
 * @returns {Standing[]}
 */
export function shownStandings(snapshot, shown) {
  return snapshot.standings.filter((standing) => shown.includes(standing.lane));
}

/**
 * Sets the colours this plugin takes from the design values of the theme
 * on `root`, as custom properties of its own; the stylesheet uses others
 * (`var(--fg)`) directly. A value can be `null`: `leader` has none unless
 * the theme sets one, so the highlight's colour stands in.
 * @param {HTMLElement} root
 * @param {ViewApi} view
 */
export function applyLook(root, view) {
  const leader = view.look.value('leader') ?? view.look.value('highlight');
  root.style.setProperty('--board-view-leader', leader ?? 'currentColor');
  root.style.setProperty('--board-view-accent', view.look.value('accent') ?? 'currentColor');
}

/** How long the latest race event stays, in milliseconds. */
export const EVENT_SHOWN_MS = 10000;
