/** How many lane cards the big-screen view puts side by side: one row for
 * up to three lanes, else two rows as even as possible. */
export function gridColumns(lanes: number): number {
  if (lanes <= 3) return Math.max(1, lanes);
  return Math.ceil(lanes / 2);
}
