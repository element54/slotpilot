// The view chooser's two tabs: the saved views (presets), which anyone may
// open or show as a QR code, and setting up a view.

export type ChooserTab = 'saved' | 'setup';

export const chooserTabs: readonly ChooserTab[] = ['saved', 'setup'];

/** The tab shown first: the saved views, unless there are none or they
 * could not be loaded (`null`). */
export function initialTab(presets: readonly unknown[] | null): ChooserTab {
  return presets !== null && presets.length > 0 ? 'saved' : 'setup';
}
