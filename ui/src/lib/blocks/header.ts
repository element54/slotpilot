// The block `header`, the head of the TV big screen (TvHeader.svelte), and
// its parts, each switched by a setting: the logos and the session's title
// on the left, the weather, the race's state and the race clock on the
// right. All are on by default, so the TV big screen, whose layout gives
// the head no settings, shows it as before.

import type { FormDescription, FormValues } from '../form/described';
import { isOn, switchSetting } from './settings';

/** The parts of the head, in its order. */
export const headerPartNames = ['logos', 'session', 'weather', 'state', 'clock'] as const;
export type HeaderPart = (typeof headerPartNames)[number];

/** The head's own settings: a switch per part, all on. */
export const headerSettings: FormDescription = headerPartNames.map((part) =>
  switchSetting(part, `blocks.header.${part}`),
);

/** Which parts of the head show with the settings `options`. */
export function headerParts(options: Readonly<FormValues>): Record<HeaderPart, boolean> {
  return Object.fromEntries(headerPartNames.map((part) => [part, isOn(options, part)])) as Record<
    HeaderPart,
    boolean
  >;
}
