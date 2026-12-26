// Lists put in order with an up and a down arrow on each row.

/** Where an arrow moves a row: one place up or down. */
export type Step = -1 | 1;

/** `list` with the row at `index` moved one `step`; the list itself at
 * either end. */
export function moveChoice<T>(list: T[], index: number, step: Step): T[] {
  const to = index + step;
  if (index < 0 || to < 0 || to >= list.length || index >= list.length) return list;
  const moved = [...list];
  [moved[index], moved[to]] = [moved[to], moved[index]];
  return moved;
}

/** Which arrow of the moved row gets the focus, now that the row is at
 * `index` of `count`: the one pressed, or the other one once the row is at
 * the end, where the one pressed is disabled. */
export function arrowAfterMove(index: number, count: number, step: Step): Step {
  if (index <= 0) return 1;
  if (index >= count - 1) return -1;
  return step;
}
