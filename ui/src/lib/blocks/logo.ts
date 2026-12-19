// The block `logo`: the logo of the display's theme (else SlotPilot's, as
// the head of the race views shows it, Logo.svelte) and the track's logo
// beside it, each switched by a setting.

import type { FormDescription, FormValues } from '../form/described';
import { isOn, switchSetting } from './settings';

/** The block's own settings: the display's logo and the track's. */
export const logoSettings: FormDescription = [
  switchSetting('display', 'blocks.logo.display'),
  switchSetting('track', 'blocks.logo.track'),
];

/** The logos shown: whether the display's, and where the track's is
 * served (`null`: none, it has none or the display hides it). */
export function logosShown(
  options: Readonly<FormValues>,
  trackLogo: string | null,
): { display: boolean; track: string | null } {
  return {
    display: isOn(options, 'display'),
    track: isOn(options, 'track') ? trackLogo : null,
  };
}
