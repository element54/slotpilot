// The block `footer`, the foot of the TV big screen (TvFooter.svelte), and
// its parts, each switched by a setting: the fastest lap, the newest race
// event for a while and the track's name. All are on by default, so the
// TV big screen, whose layout gives the foot no settings, shows it as
// before. The race event shows only if it came after the foot was mounted
// (`footerEvent`), so that one shown before a winner screen or the slide
// show covered the view does not come again.

import type { FormDescription, FormValues } from '../form/described';
import type { LogEntry } from '../views/events';
import { isOn, switchSetting } from './settings';

/** The parts of the foot, in its order. */
export const footerPartNames = ['fastest', 'event', 'track'] as const;
export type FooterPart = (typeof footerPartNames)[number];

/** The foot's own settings: a switch per part, all on. */
export const footerSettings: FormDescription = footerPartNames.map((part) =>
  switchSetting(part, `blocks.footer.${part}`),
);

/** Which parts of the foot show with the settings `options`. */
export function footerParts(options: Readonly<FormValues>): Record<FooterPart, boolean> {
  return Object.fromEntries(footerPartNames.map((part) => [part, isOn(options, part)])) as Record<
    FooterPart,
    boolean
  >;
}

/** The race event the foot shows of `log` (newest first): the newest, if
 * it is not the one that was newest when the foot was mounted (`seen`, its
 * id; `null`: none was there). */
export function footerEvent(log: readonly LogEntry[], seen: number | null): LogEntry | null {
  const newest = log[0] ?? null;
  return newest === null || newest.id === seen ? null : newest;
}
