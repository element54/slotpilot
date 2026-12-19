// The lamps of a start light, whatever shows them: outputs or LEDs. Which
// lamps a light has depends on its type.

import type { components } from './api-types';
import type { MessageKey, Params } from './i18n';

/** What kind of start light it is: five-light start lights, a traffic light
 * or a drag tree. */
export type LightType = components['schemas']['TrackProfileStartLightType'];

/** The types in the order the editor offers them. */
export const LIGHT_TYPES: readonly LightType[] = ['f1', 'traffic_light', 'drag_tree'];

/** The most red lights start lights have (five-light start lights). */
export const RED_LIGHTS = 5;

/** The most amber lights a drag tree has. */
export const AMBER_LIGHTS = 3;

/** A lamp of a start light: red 1 to 5 or amber 1 to 3 (`index` from 0),
 * green or yellow. */
export type LampSlot =
  | { color: 'red'; index: number }
  | { color: 'amber'; index: number }
  | { color: 'green' }
  | { color: 'yellow' };

/** A lamp of five-light start lights, which have no ambers. */
export type FiveLightSlot = Exclude<LampSlot, { color: 'amber' }>;

const red = (index: number) => ({ color: 'red' as const, index });
const amber = (index: number) => ({ color: 'amber' as const, index });

const FIVE_LIGHT_SLOTS: readonly FiveLightSlot[] = [
  ...Array.from({ length: RED_LIGHTS }, (_, index) => red(index)),
  { color: 'green' },
  { color: 'yellow' },
];

/** The lamps of a light of each type, in the order the pages list them:
 * five-light start lights reds 1 to 5, green, yellow; a traffic light red,
 * yellow, green; a drag tree ambers 1 to 3, green, red. */
const SLOTS: Record<LightType, readonly LampSlot[]> = {
  f1: FIVE_LIGHT_SLOTS,
  traffic_light: [red(0), { color: 'yellow' }, { color: 'green' }],
  drag_tree: [
    ...Array.from({ length: AMBER_LIGHTS }, (_, index) => amber(index)),
    { color: 'green' },
    red(0),
  ],
};

/** The lamps of five-light start lights in the order the pages list them. */
export const LAMP_SLOTS: readonly FiveLightSlot[] = FIVE_LIGHT_SLOTS;

/** The lamps a light of `type` has, in the order the pages list them. */
export function lampSlots(type: LightType): readonly LampSlot[] {
  return SLOTS[type];
}

/** Whether two slots are the same lamp. */
export function sameSlot(a: LampSlot, b: LampSlot): boolean {
  return a.color === b.color && ('index' in a ? a.index : 0) === ('index' in b ? b.index : 0);
}

/** Whether a light of `type` has the lamp `slot`. */
export function hasSlot(type: LightType, slot: LampSlot): boolean {
  return SLOTS[type].some((each) => sameSlot(each, slot));
}

/** The lamp `slot` of a light whose lamps are of any kind (outputs or
 * LEDs); `undefined` for a red or amber the light has no place for. */
export function lampOf<T>(
  lamps: { red: readonly T[]; ambers: readonly T[]; green: T; yellow: T },
  slot: LampSlot,
): T | undefined {
  switch (slot.color) {
    case 'red':
      return lamps.red[slot.index];
    case 'amber':
      return lamps.ambers[slot.index];
    default:
      return lamps[slot.color];
  }
}

/** How the pages name the lamp `slot` of a light of `type`, as a text of
 * the catalogue: "Red 2" of five-light start lights, just "Red" of a light with
 * one, "Amber 3", "Green", "Yellow". */
export function lampText(slot: LampSlot, type: LightType): { key: MessageKey; params: Params } {
  switch (slot.color) {
    case 'red':
      return type === 'f1'
        ? { key: 'profiles.light_red', params: { number: slot.index + 1 } }
        : { key: 'profiles.light_type.red', params: {} };
    case 'amber':
      return { key: 'profiles.light_type.amber', params: { number: slot.index + 1 } };
    case 'green':
      return { key: 'profiles.light_green', params: {} };
    case 'yellow':
      return { key: 'profiles.light_yellow', params: {} };
  }
}
