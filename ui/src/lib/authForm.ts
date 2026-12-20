// The form of the login and of the first administrator (AuthForm.svelte):
// what it keeps of what was typed when its request fails.

import { ApiError } from './api';

/** What the form does: create the first administrator or log in. */
export type AuthMode = 'setup' | 'login';

/** True when a failed request of the form empties the password field and
 * puts the focus there, so that the password can be typed again (the name
 * stays): any refusal of a login, wrong name or password included. A login
 * that did not reach the service keeps it to be sent again, and the first
 * administrator's form keeps what was typed. */
export function retypePassword(mode: AuthMode, failure: unknown): boolean {
  if (mode !== 'login') return false;
  return !(failure instanceof ApiError && failure.code === 'network');
}
