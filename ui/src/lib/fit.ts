// Shrink-to-fit for single lines of print, such as a name on a
// certificate: the text keeps its font size if it fits the width of its
// element, else gets smaller down to a share of it, and wraps only if even
// that is too wide. Nothing is cut off: what does not fit runs out of its
// element. And for a column of cards, such as the driver cockpit's beside
// the last lap: drawn smaller as a whole until it fits its height.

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

/** What `fitHeight` measures and sets: an element's heights and style. */
export interface FitBox {
  readonly scrollHeight: number;
  readonly clientHeight: number;
  readonly style: { setProperty(name: string, value: string): void };
}

/** The share of `boxes` that fits worst: 1 if all fit. */
function worstFit(boxes: readonly FitBox[], min: number): number {
  return Math.min(1, ...boxes.map((box) => fitScale(box.scrollHeight, box.clientHeight, min)));
}

function setFit(boxes: readonly FitBox[], share: number) {
  for (const box of boxes) box.style.setProperty('--fit', String(share));
}

/** How often `fitHeight` corrects the share it found first. */
const CORRECTIONS = 4;

/** Fits the content of each of `boxes` into its height, all at one share
 * of the full size, so that they line up: sets `--fit` on them to the
 * share the fullest fits in at, at least `min`; 1 if all fit as they are.
 * Gives the share. The content must scale with `--fit` (its design pixel
 * multiplied by it). Measured at the full size first, so that content that
 * fits again grows back, then again at the share found until all fit (a few
 * times at most), as lines and borders of whole pixels do not shrink with
 * it. Then sets `--fit-height`
 * on them to the height of the highest content, for boxes that take their
 * content's height (`flex-basis: var(--fit-height, auto)`) to be equally
 * high; `auto` while measuring. */
export function fitHeight(boxes: readonly FitBox[], min = 0.3): number {
  for (const box of boxes) box.style.setProperty('--fit-height', 'auto');
  setFit(boxes, 1);
  let share = worstFit(boxes, min);
  if (share < 1) {
    setFit(boxes, share);
    for (let again = 0; again < CORRECTIONS && share > min; again++) {
      const left = worstFit(boxes, 0);
      if (left >= 1) break;
      share = Math.max(min, share * left);
      setFit(boxes, share);
    }
  }
  const highest = Math.max(0, ...boxes.map((box) => box.scrollHeight));
  for (const box of boxes) box.style.setProperty('--fit-height', `${highest}px`);
  return share;
}

/** How often `fitLargest` halves the range the share is in: to about a
 * fiftieth of the full size. */
const HALVINGS = 5;

/** What `fitLargest` measures too: an element's widths. */
export interface FitArea extends FitBox {
  readonly scrollWidth: number;
  readonly clientWidth: number;
}

/** Fits the content of `box` into its height and its width at the largest
 * share of the full size it fits in at, at least `min`, and sets `--fit` on
 * it to that; 1 if it fits as it is. Gives the share. Unlike `fitHeight` it
 * tries shares between, as lines that wrap at the full size may not at a
 * smaller one, which then need not be as small as the first measuring says. */
export function fitLargest(box: FitArea, min = 0.3): number {
  const fits = (share: number) => {
    setFit([box], share);
    return box.scrollHeight <= box.clientHeight + 1 && box.scrollWidth <= box.clientWidth + 1;
  };
  if (fits(1)) return 1;
  let share = min;
  let tooLarge = 1;
  for (let i = 0; i < HALVINGS; i++) {
    const middle = (share + tooLarge) / 2;
    if (fits(middle)) share = middle;
    else tooLarge = middle;
  }
  setFit([box], share);
  return share;
}

/** The elements that `fitCards` fits at one share, e.g. the card columns
 * of all lanes of a view. */
export class FitGroup {
  readonly #fit: (nodes: HTMLElement[]) => void;
  readonly #nodes = new Map<HTMLElement, { width: number; height: number }>();
  readonly #resized =
    typeof ResizeObserver === 'undefined'
      ? undefined
      : new ResizeObserver((entries) => {
          // Fitting may change an element's height as well (one that takes
          // its content's height up to the room it has): only a size other
          // than the one measured asks again.
          const moved = entries.some(({ target }) => {
            const size = this.#nodes.get(target as HTMLElement);
            const node = target as HTMLElement;
            return size && (size.width !== node.clientWidth || size.height !== node.clientHeight);
          });
          if (moved) this.measure();
        });
  readonly #changed =
    typeof MutationObserver === 'undefined'
      ? undefined
      : new MutationObserver(() => this.measure());

  constructor(fit: (nodes: HTMLElement[]) => void = (nodes) => fitHeight(nodes)) {
    this.#fit = fit;
    const fonts = typeof document === 'undefined' ? undefined : document.fonts;
    void fonts?.ready.then(() => this.measure());
  }

  add(node: HTMLElement) {
    this.#nodes.set(node, { width: -1, height: -1 });
    this.#resized?.observe(node);
    this.#changed?.observe(node, { childList: true, subtree: true, characterData: true });
    this.measure();
  }

  remove(node: HTMLElement) {
    this.#nodes.delete(node);
    this.#resized?.unobserve(node);
    // A mutation observer cannot let go of one element: of all, then the
    // others again.
    this.#changed?.disconnect();
    for (const other of this.#nodes.keys()) {
      this.#changed?.observe(other, { childList: true, subtree: true, characterData: true });
    }
    this.measure();
  }

  measure() {
    const nodes = [...this.#nodes.keys()];
    this.#fit(nodes);
    for (const node of nodes) {
      this.#nodes.set(node, { width: node.clientWidth, height: node.clientHeight });
    }
  }
}

/** A Svelte action: keeps the content of the element in its height with
 * the other elements of `group` (`fitHeight`), measured again when fonts
 * have loaded, when one of them changes its size and when the content of
 * one changes (a card more or less, a longer text). The element must not
 * grow with its content (`min-height: 0` in a flex column or a grid row
 * of its own height). */
export function fitCards(node: HTMLElement, group: FitGroup) {
  let current = group;
  current.add(node);
  return {
    update(next: FitGroup) {
      if (next === current) return;
      current.remove(node);
      current = next;
      current.add(node);
    },
    destroy() {
      current.remove(node);
    },
  };
}

/** A Svelte action: keeps the content of the element in its height and
 * width by itself (`fitLargest`), e.g. one cell of a table's row, measured
 * again as `fitCards` does. */
export function fitAlone(node: HTMLElement) {
  const group = new FitGroup((nodes) => nodes.forEach((each) => fitLargest(each)));
  return { destroy: fitCards(node, group).destroy };
}
