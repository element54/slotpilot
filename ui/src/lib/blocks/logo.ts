// The block `logo`: the logo of the display's theme (else SlotPilot's, as
// the head of the race views shows it, Logo.svelte), or in its place an
// image of the layout's package (the placed block's `image`), and the
// track's logo beside it, each switched by a setting.

import type { FormDescription, FormValues } from '../form/described';
import { isOn, switchSetting } from './settings';

/** The block's own settings: the display's logo and the track's. */
export const logoSettings: FormDescription = [
  switchSetting('display', 'blocks.logo.display'),
  switchSetting('track', 'blocks.logo.track'),
];

/** The logos shown: whether the display's, where the layout's image in
 * its place is served (`null`: the display's own logo, or none), and where
 * the track's is (`null`: none, it has none or the display hides it). */
export function logosShown(
  options: Readonly<FormValues>,
  trackLogo: string | null,
  image: string | null = null,
): { display: boolean; image: string | null; track: string | null } {
  const display = isOn(options, 'display');
  return {
    display,
    image: display ? image : null,
    track: isOn(options, 'track') ? trackLogo : null,
  };
}
