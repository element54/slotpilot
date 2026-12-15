// The network settings page: the address displays and phones reach the
// service at, worked out by the service or fixed by administrators.

import type { DisplayAddressInput, DisplayAddressSettings } from './api';

/** How the address comes about. */
export type AddressMode = 'automatic' | 'fixed';

/** The mode the settings stand in. */
export function modeOf(settings: DisplayAddressSettings): AddressMode {
  return settings.fixed === null ? 'automatic' : 'fixed';
}

/** What to save for `mode` with `text` typed as the fixed address; `null`
 * while a fixed address is wanted but none typed. The service checks and
 * normalises the address. */
export function displayAddressToSave(mode: AddressMode, text: string): DisplayAddressInput | null {
  if (mode === 'automatic') return { fixed: null };
  const fixed = text.trim();
  return fixed === '' ? null : { fixed };
}
