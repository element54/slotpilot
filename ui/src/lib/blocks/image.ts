// The block `image`: an image of the layout's package (the placed block's
// `image`, served as `LayoutDetail.files` says), as large as its field
// allows, whole or filling the field. Without an image it shows nothing.

import type { FormDescription, FormValues } from '../form/described';
import { choiceSetting, chosen } from './settings';

/** How the image fits its field: whole (`contain`) or filling it, cut at
 * the edges (`cover`), as CSS's `object-fit` says it. */
export const imageFits = ['contain', 'cover'] as const;
export type ImageFit = (typeof imageFits)[number];

/** The block's own settings: how the image fits. */
export const imageSettings: FormDescription = [
  choiceSetting(
    'fit',
    'blocks.image.fit',
    imageFits.map((fit) => [fit, `blocks.image.fit.${fit}`] as const),
  ),
];

/** How the image fits with the settings `options`. */
export function imageFit(options: Readonly<FormValues>): ImageFit {
  return chosen(options, 'fit', imageFits);
}
