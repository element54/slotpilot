// The texts of failed requests, in the UI language.

import type { MessageKey, Params } from '../i18n';
import { limitParams } from '../limits';
import { MAX_SCALE } from '../scale';
import { ApiError } from './errors';
import { MAX_PHOTO_BYTES } from './roster';
import { MAX_SESSION_LIFETIME_H, MIN_SESSION_LIFETIME_H } from './settings';
import { MIN_PASSWORD_CHARS } from './users';

/** The text that explains a failed request, in the UI language. */
export function apiErrorText(
  error: unknown,
  t: (key: MessageKey, params?: Params) => string,
): string {
  const code = error instanceof ApiError ? error.code : 'internal';
  // A refused profile has rules the form does not check, such as those of
  // a file imported: the service names the one it breaks.
  const rule = error instanceof ApiError ? error.detail : undefined;
  if (code === 'invalid_profile' && rule) return t('profiles.invalid_because', { rule });
  return t(`api_error.${code}`, {
    ...limitParams,
    // Written as 1:n, without the grouping of other numbers.
    scale_max: MAX_SCALE,
    seconds: error instanceof ApiError ? (error.retryAfterS ?? 1) : 1,
    min: MIN_PASSWORD_CHARS,
    mib: MAX_PHOTO_BYTES / 1024 / 1024,
    min_h: MIN_SESSION_LIFETIME_H,
    max_h: MAX_SESSION_LIFETIME_H,
  });
}

/** Whether a failure may mean that the login changed: it is no longer
 * valid, or a right is refused, as when another administrator lowered the
 * role. */
export function loginMayHaveChanged(error: unknown): boolean {
  return error instanceof ApiError && (error.code === 'unauthorized' || error.code === 'forbidden');
}

/** The text of a failed request for a page to show; a login no longer
 * valid or a right refused also calls `onloginchange`, so the app reads
 * the login again (and asks to log in again, or follows a lower role). */
export function failureText(
  error: unknown,
  t: (key: MessageKey, params?: Params) => string,
  onloginchange: () => void,
): string {
  if (loginMayHaveChanged(error)) onloginchange();
  return apiErrorText(error, t);
}
