// Drivers for tests, as the snapshot gives them.

import type { DriverRef } from './protocol';

/** A driver named `name` ("First Last": the last of several words is the
 * last name, as the service splits old names). */
export function driverRef(id: number, name: string, more: Partial<DriverRef> = {}): DriverRef {
  const words = name.split(' ');
  const last = words.length > 1 ? (words.pop() ?? null) : null;
  return {
    id,
    name,
    first_name: words.join(' '),
    last_name: last,
    short_name: name.slice(0, 3).toUpperCase(),
    spoken_name: null,
    photo: null,
    melody: null,
    ...more,
  };
}
