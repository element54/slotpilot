import { shownName, shownTeam } from './driverNames';
import type { Translate } from './i18n';
import { limits } from './limits';
import type { RaceResult } from './api';
import type { DriverRef, Lane, Snapshot } from './protocol';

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
export function laneName(
  lanes: readonly { name?: string | null }[],
  index: number,
  t: Translate,
): string {
  return lanes[index]?.name ?? laneNumber(t, index + 1);
}

/** The lanes `result` was driven on, for their names and colours: as it
 * keeps them; an older one that does not has those of the track the service
 * has, if that is `ownTrack`, the track profile here it was driven on. */
export function resultLanes(
  result: Pick<RaceResult, 'track'>,
  ownTrack: string | null,
  snapshot: Pick<Snapshot, 'track'> | null,
): readonly { name?: string | null; color: string }[] {
  if (result.track.lanes) return result.track.lanes;
  return snapshot && snapshot.track.id === ownTrack ? snapshot.track.lanes : [];
}

/** What stands for the driver of a lane in the replay of an imported result
 * that does not know them (`driver_unknown`): the team, if one drove, else
 * that the driver is unknown; `null` on any other lane. */
export function unknownDriver(lane: Lane | undefined, t: Translate): string | null {
  if (!lane?.driver_unknown) return null;
  return lane.team ? shownTeam(lane.team, lane.drivers) : t('driver.unknown');
}

/** Whether somebody drives on `lane`, known or not: then its name is theirs
 * and the lane's own stands beside it. */
export function isDriven(lane: Lane | undefined): boolean {
  return lane !== undefined && (lane.driver !== null || lane.driver_unknown === true);
}

/** What a race view calls a lane: its driver, else the lane's name. */
export function laneLabel(lanes: Lane[], index: number, t: Translate): string {
  const driver = lanes[index]?.driver;
  return driver ? shownName(driver) : (unknownDriver(lanes[index], t) ?? laneName(lanes, index, t));
}

/** What announcements call a driver: the spoken name, else the first name,
 * never the last name. */
export function spokenDriver(driver: Pick<DriverRef, 'first_name' | 'spoken_name'>): string {
  return driver.spoken_name ?? driver.first_name;
}

/** How announcements say a lane: its driver, else the lane's name. */
export function laneSpokenLabel(lanes: Lane[], index: number, t: Translate): string {
  const driver = lanes[index]?.driver;
  return driver
    ? spokenDriver(driver)
    : (unknownDriver(lanes[index], t) ?? laneName(lanes, index, t));
}

/** Letters and digits of `text`, uppercased ("ß" becomes "SS"). */
export function letters(text: string): string[] {
  return [...text].filter((c) => /[\p{L}\p{N}]/u.test(c)).flatMap((c) => [...c.toUpperCase()]);
}

/** A short name for a driver or a team, whose `name` is given on one line:
 * three letters of the last word (of a driver's last name, if there is one),
 * else of the whole name; `null` if the name has fewer than three. Matches
 * `suggest_short_name` in slotpilot-store. */
export function suggestShortName(name: string): string | null {
  const words = name.trim().split(/\s+/);
  const lastWord = letters(words[words.length - 1] ?? '');
  const length = limits.short_name_chars;
  const source = lastWord.length >= length ? lastWord : letters(name);
  return source.length >= length ? source.slice(0, length).join('') : null;
}
