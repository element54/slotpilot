// Layouts, the race views of one's own, and what displays read to show
// the race views of packages.

import type { LayoutFile } from '../blockLayouts/format';
import { CertificateDesignsApi } from './certificateDesigns';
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
function layoutFilePath(id: string, path: string): string {
  const parts = path.split('/').map(encodeURIComponent).join('/');
  return `/api/layouts/${partPath(id)}/files/${parts}`;
}

export class LayoutsApi extends CertificateDesignsApi {
  /** The layouts (anyone), sorted by id, those that are off or have a
   * problem too. */
  layouts(): Promise<LayoutSummary[]> {
    return this.request('GET', '/api/layouts');
  }

  /** The layout `id` as the UI draws it (anyone), also one that is off;
   * `unknown_layout` if there is none, `layout_unusable` if it has a
   * problem. */
  layout(id: string): Promise<LayoutDetail> {
    return this.request('GET', `/api/layouts/${partPath(id)}`);
  }

  /** What displays need for the race views of packages (anyone): the
   * layouts and plugins that are on and usable, with the revision of the
   * views. */
  viewPackages(): Promise<ViewPackages> {
    return this.request('GET', '/api/views');
  }

  /** Makes a layout (administrators), on at once: the starter layout, a
   * copy of the layout `copy_of` with its images (`unknown_layout`,
   * `layout_unusable`) or the `layout` given (`layout_invalid` with
   * `details.field`), in the package `package` says (a new one named as
   * the layout without it); its id comes from the name. */
  createLayout(layout: NewLayout): Promise<LayoutDetail> {
    return this.request('POST', '/api/layouts', layout);
  }

  /** Replaces the name and the whole layout of the layout `id`
   * (administrators); the images it no longer names are removed.
   * `layout_invalid` with `details.field` (`name`,
   * `layout.variants.wide.blocks[3].x`) for a value against the rules. */
  updateLayout(id: string, change: LayoutChange): Promise<LayoutDetail> {
    return this.request('PUT', `/api/layouts/${partPath(id)}`, change);
  }

  /** Puts the image `file` into the layout `id` at `path`
   * (administrators), e.g. `images/sponsor.png`, its content fitting the
   * extension. The layout names it with `updateLayout` after; until then
   * the answer's `files` do not list it. */
  putLayoutFile(id: string, path: string, file: Blob): Promise<LayoutDetail> {
    return this.send('PUT', layoutFilePath(id, path), {
      headers: { 'Content-Type': file.type || 'application/octet-stream' },
      body: file,
    });
  }

  /** Takes the image at `path` out of the layout `id` (administrators);
   * one the layout still names is refused with `layout_invalid`, `reason`
   * `missing_file`. */
  deleteLayoutFile(id: string, path: string): Promise<LayoutDetail> {
    return this.request('DELETE', layoutFilePath(id, path));
  }
}
