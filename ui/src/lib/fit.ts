// Shrink-to-fit for single lines of print, such as a name on a
// certificate: the text keeps its font size if it fits the width of its
// element, else gets smaller down to a share of it, and wraps only if even
// that is too wide.

import { fitScale } from './certificates';

export interface FitOptions {
  /** The smallest share of the font size to shrink to, e.g. 0.45. */
  min?: number;
  /** The share of the font size to wrap at when even `min` is too wide
   * for one line; at least `min`. */
  wrap?: number;
  /** Anything whose change asks to measure again, e.g. the text. */
  key?: unknown;
}

/** A Svelte action: shrinks the element's text to fit its width on one
 * line, or wraps it, measured again when the fonts have loaded and when
 * `key` changes. */
export function fit(node: HTMLElement, options: FitOptions = {}) {
  let min = options.min ?? 0.45;
  let wrap = options.wrap ?? 0.7;

  function measure() {
    node.style.fontSize = '';
    node.style.whiteSpace = 'nowrap';
    const base = parseFloat(getComputedStyle(node).fontSize);
    const scale = fitScale(node.scrollWidth, node.clientWidth, min);
    if (scale < 1) node.style.fontSize = `${base * scale}px`;
    // Still too wide even at the smallest size: let it wrap, a little
    // larger again.
    if (node.scrollWidth > node.clientWidth + 1) {
      node.style.fontSize = `${base * Math.max(min, wrap)}px`;
      node.style.whiteSpace = 'normal';
    }
  }

  measure();
  void document.fonts?.ready.then(measure);

  return {
    update(next: FitOptions = {}) {
      min = next.min ?? 0.45;
      wrap = next.wrap ?? 0.7;
      measure();
    },
  };
}
