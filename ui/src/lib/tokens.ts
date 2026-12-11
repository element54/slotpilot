// API tokens for programs (`TokensPage.svelte`): how long a new one lasts,
// what the list shows of each, and how a program sends one.

import type { ApiToken } from './api';

/** The choices for how long a new token lasts, in days; `null`: for good. */
export const expiryChoices: readonly (number | null)[] = [null, 7, 30, 90, 365];

/** Where a token stands: counting, or expired (until it is revoked). */
export function tokenState(token: ApiToken): 'active' | 'expired' {
  return token.expired ? 'expired' : 'active';
}

/** The header a program sends with every request. */
export function authorizationHeader(secret: string): string {
  return `Authorization: Bearer ${secret}`;
}

/** A call with the token from the command line, against the service at
 * `origin` (e.g. `http://track.local:8080`). */
export function curlExample(origin: string, secret: string): string {
  return `curl -H "${authorizationHeader(secret)}" ${origin}/api/me`;
}
