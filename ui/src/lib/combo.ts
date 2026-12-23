// Combo boxes (ComboBox.svelte): a text field typed in freely, with a list
// to pick from.

/** An entry of a combo box's list: the text the field takes when it is
 * picked, and what the list shows for it, with an optional second line
 * in smaller print (`detail`). */
export interface ComboOption {
  value: string;
  text: string;
  detail?: string;
  /** The heading the entry is listed under (entries of a group follow
   * each other). */
  group?: string;
  /** Shown, but cannot be picked. */
  disabled?: boolean;
  /** Makes something new of what was typed, at the end of the list: never
   * active by itself, so Enter alone does not pick it. */
  creates?: boolean;
}

/** An entry heading a combo box's list that does something instead of
 * filling the field, e.g. starting a search; the list stays open. */
export interface ComboAction {
  text: string;
  disabled?: boolean;
  run: () => void;
}

/** The highest the list grows (as `max-height` of `.combo-list` in
 * app.css), plus its gap to the field. */
const LIST_ROOM = 244;

/** The entry active after an arrow key in a list of `count` entries
 * (`-1`: none), going round at either end and passing over the entries
 * `skips` says cannot be picked. */
export function activeAfterKey(
  active: number,
  count: number,
  key: 'ArrowDown' | 'ArrowUp',
  skips: (index: number) => boolean = () => false,
): number {
  if (count === 0) return -1;
  const step = key === 'ArrowDown' ? 1 : count - 1;
  let next =
    active < 0 || active >= count ? (key === 'ArrowDown' ? 0 : count - 1) : (active + step) % count;
  for (let tried = 0; tried < count; tried++) {
    if (!skips(next)) return next;
    next = (next + step) % count;
  }
  return -1;
}

/** The first entry that typing makes active (`-1`: none). */
export function firstPickable(options: ComboOption[]): number {
  return options.findIndex((option) => !option.disabled && !option.creates);
}

/** Where the list floats (fixed, in pixels of the window): below the
 * field, or above it when there is too little room below and more above;
 * `top` or `bottom` is `null` for the side not used. */
export function listPlace(
  field: { left: number; top: number; bottom: number; width: number },
  windowHeight: number,
): { left: number; minWidth: number; top: number | null; bottom: number | null } {
  const below = windowHeight - field.bottom;
  const up = below < LIST_ROOM && field.top > below;
  return {
    left: field.left,
    minWidth: field.width,
    top: up ? null : field.bottom + 4,
    bottom: up ? windowHeight - field.top + 4 : null,
  };
}
