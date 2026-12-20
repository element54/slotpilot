// The block `signup-qr`: the QR codes of the guests' sign-up
// (SignupPoster.svelte, as the slide show shows them), the Wi-Fi's first
// if one is set and wished, then the sign-up page's, while race control
// has the sign-up open. A display learns of the opening from the status
// (`Status.signups.open`) and reads what the codes carry, the key and the
// Wi-Fi's name, from `GET /api/signup/codes`, which gives them while the
// sign-up is open, whatever the slide show's settings. It reads again
// whenever the status says the codes changed (`Status.signups.revision`:
// an opening with a new key, the Wi-Fi), and a while after a read that
// failed. While the sign-up is closed the field stays empty; a preview
// shows the codes of an example opening.

import type { Api, SignupCodes } from '../api';
import { linkBase } from '../displayAddress';
import type { FormDescription, FormValues } from '../form/described';
import type { Status } from '../protocol';
import { isOn, switchSetting } from './settings';

/** The block's own settings: the Wi-Fi's code beside the link's. */
export const signupQrSettings: FormDescription = [switchSetting('wifi', 'blocks.signup_qr.wifi')];

/** The opening a preview shows: an example key, without a Wi-Fi. */
export const SAMPLE_SIGNUP: SignupCodes = { key: 'example', wifi_name: null };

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

/** When the block reads the codes: a key that changes whenever what they
 * carry changes, `null` while it reads none. */
export function signupReadKey(status: Status | null, preview: boolean): string | null {
  if (signupWanted(status, preview) !== 'read') return null;
  return String(status?.signups.revision ?? '');
}

/** The codes shown: the opening's key and the Wi-Fi's name (`null`:
 * without its code); `null` for none, the field stays empty. */
export function signupShown(
  wanted: SignupWanted,
  read: SignupCodes | null,
  options: Readonly<FormValues>,
): { key: string; wifiName: string | null } | null {
  const opening = wanted === 'sample' ? SAMPLE_SIGNUP : wanted === 'read' ? read : null;
  if (opening === null) return null;
  return {
    key: opening.key,
    wifiName: isOn(options, 'wifi') ? opening.wifi_name : null,
  };
}

/** What the block reads: the codes of the opening (`null` while the
 * sign-up is closed) and where phones reach the service. */
export interface SignupSight {
  signup: SignupCodes | null;
  origin: string;
}

/** How the block reads the sign-up. */
export type SignupReader = () => Promise<SignupSight>;

/** Reads the sign-up from `api` without a login, for a page at `page`:
 * the codes, and the address of the links as the slide show's (the
 * page's own while the address for displays cannot be read). */
export async function readSignup(
  api: Pick<Api, 'signupCodes' | 'displayAddress'>,
  page: { origin: string; hostname: string },
): Promise<SignupSight> {
  const [signup, display] = await Promise.all([
    api.signupCodes(),
    api.displayAddress().catch(() => null),
  ]);
  return { signup, origin: linkBase(page, display).origin };
}

/** How long the block waits after a read that failed before it reads
 * again. */
export const SIGNUP_RETRY_MS = 15_000;

/** Reads the sign-up with `load` and hands what it read to `show`; after
 * a read that failed it hands `null` and reads again `retryMs` later.
 * Gives the function that stops it. */
export function followSignup(
  load: SignupReader,
  show: (sight: SignupSight | null) => void,
  retryMs = SIGNUP_RETRY_MS,
): () => void {
  let stopped = false;
  let retry: ReturnType<typeof setTimeout> | undefined;
  const read = (): void => {
    load().then(
      (sight) => {
        if (!stopped) show(sight);
      },
      () => {
        if (stopped) return;
        show(null);
        retry = setTimeout(read, retryMs);
      },
    );
  };
  read();
  return () => {
    stopped = true;
    clearTimeout(retry);
  };
}
