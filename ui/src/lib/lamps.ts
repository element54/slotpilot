// The lamps of a start light, whatever shows them: outputs or LEDs.

/** The most red lights start lights have. */
export const RED_LIGHTS = 5;

/** A lamp of a start light: red 1 to 5 (`index` from 0), green or yellow. */
export type LampSlot = { color: 'red'; index: number } | { color: 'green' } | { color: 'yellow' };

/** The lamps of a start light in the order the pages list them. */
export const LAMP_SLOTS: readonly LampSlot[] = [
  ...Array.from({ length: RED_LIGHTS }, (_, index) => ({ color: 'red' as const, index })),
  { color: 'green' },
  { color: 'yellow' },
];
