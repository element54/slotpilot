// The layouts of the race views built into SlotPilot. Such a layout carries
// an internal mark of how it is drawn, which never goes into a package: as
// a grid like any layout, or as the stack of the view's old parts, the
// children of one root with the view's old styles, so that the page has
// the same elements and styles as before and the view looks the same to
// the pixel. Copied as a layout of one's own, only the layout goes; the
// copy is drawn as a grid. See docs/development/views.md, "The layout
// format in the UI".

import type { LayoutFile } from './format';

/** How a layout built in is drawn: as a grid, or as a stack of its blocks
 * in the view's old root. */
export type Arrangement = 'stack' | 'grid';

export interface BuiltinLayout {
  readonly layout: LayoutFile;
  readonly arrangement: Arrangement;
  /** For a stack, the root its blocks are the children of: the view's old
   * root element, with its styles. */
  readonly root?: string;
}

/** The layout a copy of `builtin` as a layout of one's own starts with: its
 * layout alone, as a copy of its own. */
export function layoutToCopy(builtin: BuiltinLayout): LayoutFile {
  return { variants: structuredClone(builtin.layout.variants) };
}
