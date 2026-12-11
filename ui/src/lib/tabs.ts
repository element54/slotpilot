// Moving between the tabs of a tab list with the keyboard (Tabs.svelte).

/** The tab a key moves to from `current`, or null for a key tab lists do
 * not use: arrows step in a circle, Home and End go to the ends. */
export function tabAfterKey<T extends string>(
  tabs: readonly T[],
  current: string,
  key: string,
): T | null {
  if (tabs.length === 0) return null;
  const index = Math.max(0, tabs.indexOf(current as T));
  switch (key) {
    case 'ArrowRight':
      return tabs[(index + 1) % tabs.length];
    case 'ArrowLeft':
      return tabs[(index - 1 + tabs.length) % tabs.length];
    case 'Home':
      return tabs[0];
    case 'End':
      return tabs[tabs.length - 1];
    default:
      return null;
  }
}
