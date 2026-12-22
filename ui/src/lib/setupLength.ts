// The length of the chosen kind in race control's setup: the race
// profile's laps or duration (practice's time limit, qualifying's laps
// or duration), which race control may change for the next runs.

import type { MessageKey } from './i18n';
import { minutes, positiveSeconds, seconds, wholeAtLeastOne } from './profiles/shared';
import type { ClientMessage, SessionKind, SetupLength } from './protocol';

/** The field of the length, as the race profile editor names it. */
export interface LengthField {
  kind: SessionKind;
  /** Whether it counts laps, else minutes. */
  laps: boolean;
  label: MessageKey;
  /** What it shows: the changed length, else the profile's, in laps or
   * minutes. */
  value: number;
  /** The profile's own length, in laps or minutes. */
  profile: number;
  /** Whether race control set another length than the profile's. */
  changed: boolean;
}

/** The field for `setup` from the status; `null` where there is no
 * length to change (a mini race, a knock-out race of one run, practice
 * that ends freely). */
export function lengthField(setup: SetupLength | null | undefined): LengthField | null {
  if (!setup) return null;
  const laps = setup.profile.kind === 'laps';
  const amount = (length: SetupLength['profile']) =>
    length.kind === 'laps' ? length.laps : minutes(length.duration_s);
  return {
    kind: setup.kind,
    laps,
    label: laps
      ? 'profiles.laps'
      : setup.kind === 'practice'
        ? 'profiles.practice_limit_min'
        : 'profiles.duration_min',
    value: amount(setup.changed ?? setup.profile),
    profile: amount(setup.profile),
    changed: setup.changed !== null,
  };
}

/** The command that sets the length typed into `field` (`null` while
 * empty), or `null` if it is no length: laps a whole number from 1, a
 * duration above 0. The profile's own length takes the change back. */
export function setLength(field: LengthField, typed: number | null): ClientMessage | null {
  if (field.laps) {
    if (!wholeAtLeastOne(typed)) return null;
    return { type: 'set_length', kind: field.kind, length: { kind: 'laps', laps: typed } };
  }
  if (typed === null || !positiveSeconds(typed * 60)) return null;
  return {
    type: 'set_length',
    kind: field.kind,
    length: { kind: 'time', duration_s: seconds(typed) },
  };
}

/** The command that takes the length of `field` back to the profile's. */
export function resetLength(field: LengthField): ClientMessage {
  return { type: 'set_length', kind: field.kind, length: null };
}
