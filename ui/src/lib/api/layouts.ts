// Layouts, the race views of one's own, and what displays read to show
// the race views of packages.

import type { LayoutFile } from '../blockLayouts/format';
import { partPath } from './extensions';
import type { Schemas } from './schemas';

/** A layout, a race view of one's own, in the list: whether it is on, the
 * variants it has, or its `problem` if it cannot be used. */
export type LayoutSummary = Schemas['LayoutSummary'];
/** A layout as the UI draws it: the layout as its manifest holds it
 * (`layout`, every default filled in, images as paths in the package),
 * whether it is on and the address of each image by its path (`files`,
 * `?v=` changes with each image). Its `layout` has the shape of
 * `LayoutFile` in `blockLayouts/format.ts`. */
export type LayoutDetail = Schemas['LayoutDetail'];
export type LayoutVariantName = Schemas['LayoutVariantName'];
/** What displays read to show the race views of packages: the layouts
 * that are on and usable, and the revision `status.views_revision`
 * carries. */
export type ViewPackages = Schemas['ViewPackages'];

/** A layout to make: its name and, at most one of them, the id of a
 * layout to copy or a layout to start from (neither: the starter layout). */
export type NewLayout = Omit<Schemas['NewLayout'], 'layout'> & { layout?: LayoutFile };
/** What a layout's name and layout become, all at once; a `LayoutDetail`
 * read is taken as it is. */
export type LayoutChange = Omit<Schemas['LayoutChange'], 'layout'> & { layout: LayoutFile };

/** Where administrators put or delete the image `path` of the layout
 * `id` (`<package>/<part>`). */
export function layoutFilePath(id: string, path: string): string {
  const parts = path.split('/').map(encodeURIComponent).join('/');
  return `/api/layouts/${partPath(id)}/files/${parts}`;
}
