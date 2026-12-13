// What saving a track profile does with its logo: the form shows the
// logo of the profile edited (or, for a copy, of the original) and keeps
// it, replaces it or removes it; the logo is sent once the profile is
// saved (`applyImageChange`).

import type { ImageChange } from './imageChange';

/** The profile a track form saves: an existing one (`editing`, its id),
 * else a new one, possibly a copy of `copyOf`. */
export interface LogoTarget {
  editing: string | null;
  copyOf: string | null;
}

export interface LogoPlan {
  /** The profile whose logo a new profile takes along when it is created
   * (`logo_from`): the original of a copy whose logo is kept. */
  logoFrom: string | null;
  /** Whether the profile saved has a logo already, so removing it means
   * deleting one. */
  hadLogo: boolean;
}

/** The plan for `target`, whose logo (or its original's) is `saved` (its
 * address, `null`: none), changed by `change`. */
export function logoPlan(target: LogoTarget, saved: string | null, change: ImageChange): LogoPlan {
  const copy = target.editing === null ? target.copyOf : null;
  return {
    logoFrom: copy !== null && saved !== null && change.kind === 'keep' ? copy : null,
    hadLogo: target.editing !== null && saved !== null,
  };
}
