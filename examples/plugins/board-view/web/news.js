// @ts-check
// The latest race event: a block of this example plugin, for a field of
// a layout. It shows the latest race event with a text for a while, else
// the club (the plugin's setting), and the race clock if its setting in
// the layout says so. A default export with `mount` works as well as a
// named one.

import { EVENT_SHOWN_MS, applyLook, element, stylesheet } from './shared.js';

/** @import { BlockApi, BlockModule } from 'slotpilot-plugin' */

/** @type {BlockModule} */
export default {
  /**
   * @param {HTMLElement} target
   * @param {BlockApi} block
   */
  mount(target, block) {
    const root = element(target, 'div', 'board-view-block');
    const text = element(target, 'div', 'board-view-block-text');
    const clock = element(target, 'div', 'board-view-block-clock');
    root.append(stylesheet(target), text, clock);
    target.append(root);

    /** @type {string | null} */
    let latest = null;
    /** @type {string | null} */
    let look = null;

    const draw = () => {
      if (look !== block.look.revision) {
        look = block.look.revision;
        applyLook(root, block);
      }
      text.textContent = latest ?? String(block.plugin?.settings.club ?? '');
      root.classList.toggle('event', latest !== null);
      const showClock = block.options.clock !== false;
      clock.textContent = showClock ? block.format.raceClock(block.snapshot.elapsed_ms) : '';
      // A narrow field: the text alone. `unit` is the size of a design
      // pixel of the layout, which the stylesheet has as `--v`.
      root.classList.toggle('narrow', block.area.width < 320 * block.unit);
    };

    /** @type {ReturnType<typeof setTimeout> | null} */
    let fading = null;
    const hear = block.onAnnouncement((announcement) => {
      if (announcement.text === null) return;
      latest = announcement.text;
      if (fading !== null) clearTimeout(fading);
      fading = setTimeout(() => {
        fading = null;
        latest = null;
        draw();
      }, EVENT_SHOWN_MS);
      draw();
    });

    draw();
    const stop = block.subscribe(draw);

    return {
      unmount() {
        stop();
        hear();
        if (fading !== null) clearTimeout(fading);
        root.remove();
      },
    };
  },
};
