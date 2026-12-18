// Shrink-to-fit for single lines of print, such as a name on a
// certificate: the text keeps its font size if it fits the width of its
// element, else gets smaller down to a share of it, and wraps only if even
// that is too wide. Nothing is cut off: what does not fit runs out of its
// element.

import { fitScale } from './certificates';

interface FitOptions {
  /** The smallest share of the font size to shrink to, e.g. 0.45. */
  min?: number;
  /** The share of the font size to wrap at when even `min` is too wide
   * for one line; at least `min`. The same as `min` wraps at the smallest
   * size (a certificate design's `min_size`). */
  wrap?: number;
  /** Keep the text's line breaks (a free text of a certificate design). */
  breaks?: boolean;
  /** Anything whose change asks to measure again, e.g. the text. */
  key?: unknown;
  /** Told after each measuring, e.g. to see whether the text runs out of
   * its box. */
  onfit?: (node: HTMLElement) => void;
}

/** How a line is fitted: the share of the font size it is set in, and
 * whether it wraps. */
export interface FitPlan {
  scale: number;
  wrap: boolean;
}

/** How to fit a line `natural` wide at its full size into `available`:
 * as it is if it fits; else smaller, down to `min`; and if even that is
 * too wide (more than a pixel), wrapped at `wrap` (between `min` and the
 * full size). A line without width (not laid out) is left as it is. */
export function fitPlan(natural: number, available: number, min: number, wrap: number): FitPlan {
  // Not laid out (yet): nothing to go by.
  if (natural <= 0 || available <= 0) return { scale: 1, wrap: false };
  const scale = fitScale(natural, available, min);
  if (natural * scale <= available + 1) return { scale, wrap: false };
  return { scale: Math.min(1, Math.max(min, wrap)), wrap: true };
}

/** A Svelte action: shrinks the element's text to fit its width on one
 * line, or wraps it, measured again when fonts have loaded, when `key`
 * changes (once the page shows the new text: an action's update runs
 * before the text inside it is updated) and when the element's width
 * changes (a field resized in the certificate design editor). The
 * element's font size must come from its parent or a stylesheet, since
 * the action sets its own. */
export function fit(node: HTMLElement, options: FitOptions = {}) {
  let current = options;

  function measure() {
    const min = current.min ?? 0.45;
    const wrap = current.wrap ?? 0.7;
    node.style.fontSize = '';
    node.style.whiteSpace = current.breaks ? 'pre' : 'nowrap';
    const base = parseFloat(getComputedStyle(node).fontSize);
    const plan = fitPlan(node.scrollWidth, node.clientWidth, min, wrap);
    if (plan.scale < 1) node.style.fontSize = `${base * plan.scale}px`;
    // Still too wide (as planned, or as the font sets it): wrap it.
    if (plan.wrap || node.scrollWidth > node.clientWidth + 1) {
      node.style.fontSize = `${base * Math.min(1, Math.max(min, wrap))}px`;
      node.style.whiteSpace = current.breaks ? 'pre-wrap' : 'normal';
    }
    current.onfit?.(node);
  }

  measure();
  const fonts = typeof document === 'undefined' ? undefined : document.fonts;
  void fonts?.ready.then(measure);
  // A font of a design's own loads only once something uses it.
  fonts?.addEventListener?.('loadingdone', measure);
  // Only a new width asks again: measuring changes the height itself.
  let width = node.clientWidth;
  const resized =
    typeof ResizeObserver === 'undefined'
      ? undefined
      : new ResizeObserver(() => {
          if (node.clientWidth === width) return;
          width = node.clientWidth;
          measure();
        });
  resized?.observe(node);

  return {
    update(next: FitOptions = {}) {
      current = next;
      measure();
      void Promise.resolve().then(measure);
    },
    destroy() {
      fonts?.removeEventListener?.('loadingdone', measure);
      resized?.disconnect();
    },
  };
}
