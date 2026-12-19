// The block `signup-qr`: the QR codes of the guests' sign-up
// (SignupPoster.svelte, as the slide show shows them), the Wi-Fi's first
// if one is set and wished, then the sign-up page's, while race control
// has the sign-up open. A display learns of the opening from the status
// (`Status.signups.open`) and reads its key as the slide show does
// (`GET /api/slideshow`, which gives it while the sign-up's slide is on):
// race control decides there whether displays show the codes. While the
// sign-up is closed the field stays empty; a preview shows the codes of an
// example opening.

import type { SignupSlide } from '../api';
import type { FormDescription, FormValues } from '../form/described';
import type { Status } from '../protocol';
import { isOn, switchSetting } from './settings';

/** The block's own settings: the Wi-Fi's code beside the link's. */
export const signupQrSettings: FormDescription = [switchSetting('wifi', 'blocks.signup_qr.wifi')];

/** The opening a preview shows: an example key, without a Wi-Fi. */
export const SAMPLE_SIGNUP: SignupSlide = { key: 'example', wifi_name: null };

/** What the block needs: the example of a preview, the opening read from
 * the service (while the sign-up is open, or before the status tells),
 * or nothing while it is closed. */
export type SignupWanted = 'sample' | 'read' | 'closed';

/** What the block needs with `status` (`null`: not known yet). */
export function signupWanted(status: Status | null, preview: boolean): SignupWanted {
  if (preview) return 'sample';
  if (status === null) return 'read';
  return status.signups.open ? 'read' : 'closed';
}

/** The codes shown: the opening's key and the Wi-Fi's name (`null`:
 * without its code); `null` for none, the field stays empty. */
export function signupShown(
  wanted: SignupWanted,
  read: SignupSlide | null,
  options: Readonly<FormValues>,
): { key: string; wifiName: string | null } | null {
  const opening = wanted === 'sample' ? SAMPLE_SIGNUP : wanted === 'read' ? read : null;
  if (opening === null) return null;
  return {
    key: opening.key,
    wifiName: isOn(options, 'wifi') ? opening.wifi_name : null,
  };
}
