import type { Translate } from './i18n';
import type { Lane } from './protocol';

/** A lane by its number ("Lane 2"); lanes count from 1 for people. */
export function laneNumber(t: Translate, number: number): string {
  return t('lane.name', { number });
}

/** Whether `lane` is among `lanes` (`null`: all); `lane` `null`, the
 * whole race, is always shown. */
export function laneShown(lane: number | null, lanes: readonly number[] | null): boolean {
  return lane === null || lanes === null || lanes.includes(lane);
}

/** The lane's name from the track profile, or its number for lanes
 * without one. */
export function laneName(lanes: Lane[], index: number, t: Translate): string {
  return lanes[index]?.name ?? laneNumber(t, index + 1);
}

/** What a race view calls a lane: its driver, else the lane's name. */
export function laneLabel(lanes: Lane[], index: number, t: Translate): string {
  return lanes[index]?.driver?.name ?? laneName(lanes, index, t);
}

/** How announcements say a lane: its driver's spoken name, else as
 * written, else the lane's name. */
export function laneSpokenLabel(lanes: Lane[], index: number, t: Translate): string {
  const driver = lanes[index]?.driver;
  return driver?.spoken_name ?? laneLabel(lanes, index, t);
}

/** Letters and digits of `text`, uppercased ("ß" becomes "SS"). */
function letters(text: string): string[] {
  return [...text].filter((c) => /[\p{L}\p{N}]/u.test(c)).flatMap((c) => [...c.toUpperCase()]);
}

/** A short name for a driver: three letters of the last word of the name,
 * else of the whole name; `null` if the name has fewer than three. Matches
 * `suggest_short_name` in slotpilot-store. */
export function suggestShortName(name: string): string | null {
  const words = name.trim().split(/\s+/);
  const lastWord = letters(words[words.length - 1] ?? '');
  const source = lastWord.length >= 3 ? lastWord : letters(name);
  return source.length >= 3 ? source.slice(0, 3).join('') : null;
}
