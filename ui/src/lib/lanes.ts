import type { Lane } from './protocol';

/** The lane's name from the track profile, or `fallback(number)` for
 * lanes without one; lanes count from 1 for people. */
export function laneName(
  lanes: Lane[],
  index: number,
  fallback: (number: number) => string,
): string {
  return lanes[index]?.name ?? fallback(index + 1);
}

/** What a race view calls a lane: its driver, else the lane's name. */
export function laneLabel(
  lanes: Lane[],
  index: number,
  fallback: (number: number) => string,
): string {
  return lanes[index]?.driver?.name ?? laneName(lanes, index, fallback);
}

/** How announcements say a lane: its driver's spoken name, else as
 * written, else the lane's name. */
export function laneSpokenLabel(
  lanes: Lane[],
  index: number,
  fallback: (number: number) => string,
): string {
  const driver = lanes[index]?.driver;
  return driver?.spoken_name ?? laneLabel(lanes, index, fallback);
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
