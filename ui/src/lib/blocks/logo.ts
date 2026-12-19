// The block `logo`: the one logo of a race view (lib/views/logo.ts: the
// track's, else the logo of the display's theme, else SlotPilot's), and in
// front of it an image of the layout's package (the placed block's
// `image`). Two settings say which may show: `display` the theme's logo
// (SlotPilot's without one) and the layout's image, `track` the track's
// logo. Both are on by default; with both, the image comes first, then the
// track's logo, then the theme's. A layout saved when the block showed two
// logos side by side keeps its settings: each still allows its logos, and
// the block shows the first of them.

import type { FormDescription, FormValues } from '../form/described';
import { isOn, switchSetting } from './settings';

/** The block's own settings: the display's logo and the track's. */
export const logoSettings: FormDescription = [
  switchSetting('display', 'blocks.logo.display'),
  switchSetting('track', 'blocks.logo.track'),
];

/** The logos the block may show, in turn: the layout's image (`null`:
 * none), the track's logo (`null`: none, it has none or the display hides
 * it) and whether the theme's logo (else SlotPilot's) comes last. `shown`
 * says whether the display shows its logo at all; the layout's image is
 * the layout's own and shows anyway. */
export function logosShown(
  options: Readonly<FormValues>,
  trackLogo: string | null,
  shown: boolean,
  image: string | null = null,
): { image: string | null; track: string | null; theme: boolean } {
  const display = isOn(options, 'display');
  return {
    image: display ? image : null,
    track: shown && isOn(options, 'track') ? trackLogo : null,
    theme: shown && display,
  };
}
