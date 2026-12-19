// @ts-check
// The lap board: a race view of this example plugin. It shows the club
// (the plugin's setting), the race clock, a row per lane shown (laps,
// last and best lap) and the latest race event, and keeps them up to date
// while it is mounted.

import { EVENT_SHOWN_MS, applyLook, element, shownStandings, stylesheet } from './shared.js';

/** @import { ViewApi, ViewHandle } from 'slotpilot-plugin' */

/**
 * Shows the board in `target`; SlotPilot calls it when the view is shown.
 * @param {HTMLElement} target
 * @param {ViewApi} view
 * @returns {ViewHandle}
 */
export function mount(target, view) {
  const root = element(target, 'div', 'board-view');
  const club = element(target, 'h1', 'board-view-club');
  const clock = element(target, 'div', 'board-view-clock');
  const rows = element(target, 'div', 'board-view-rows');
  const news = element(target, 'div', 'board-view-news');
  root.append(stylesheet(target), club, clock, rows, news);
  target.append(root);

  /** @type {string | null} */
  let look = null;

  const draw = () => {
    // The theme's colours, read again only when the look changed.
    if (look !== view.look.revision) {
      look = view.look.revision;
      applyLook(root, view);
    }
    club.textContent = String(view.plugin?.settings.club ?? '');
    clock.textContent = view.format.raceClock(view.snapshot.elapsed_ms);
    const best = view.options.best !== false;
    const shown = shownStandings(view.snapshot, view.lanes.shown).slice(
      0,
      Number(view.options.rows ?? 8),
    );
    rows.replaceChildren(
      ...shown.map((standing, place) => {
        const row = element(target, 'div', place === 0 ? 'board-view-row leader' : 'board-view-row');
        row.append(
          element(target, 'span', 'board-view-place', String(place + 1)),
          element(target, 'span', 'board-view-name', view.format.laneName(standing.lane)),
          element(target, 'span', 'board-view-laps', String(standing.laps)),
          element(target, 'span', 'board-view-time', view.format.lapTime(standing.last_lap_ms)),
        );
        if (best) {
          row.append(
            element(target, 'span', 'board-view-time', view.format.lapTime(standing.best_lap_ms)),
          );
        }
        return row;
      }),
    );
  };

  // The latest race event with a text, for a while.
  /** @type {ReturnType<typeof setTimeout> | null} */
  let fading = null;
  const hear = view.onAnnouncement((announcement) => {
    if (announcement.text === null) return;
    news.textContent = announcement.text;
    if (fading !== null) clearTimeout(fading);
    fading = setTimeout(() => {
      fading = null;
      news.textContent = '';
    }, EVENT_SHOWN_MS);
  });

  draw();
  const stop = view.subscribe(draw);

  return {
    // Takes away all it added and ends all it started.
    unmount() {
      stop();
      hear();
      if (fading !== null) clearTimeout(fading);
      root.remove();
    },
  };
}
