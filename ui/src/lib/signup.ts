// Guests signing themselves up by QR code: what the guests' page keeps of
// their sign-ups, checks before sending and sends; the address the QR
// code of the sign-up carries, and the link to the phone view.

import { limits } from './limits';
import { ApiError, type GuestSignup, type SignupCar, type SignupInput } from './api';
import { viewFromPreset, viewUrl } from './views/route';
import { builtinViewId } from './views/viewIds';

/** The longest names, maker and model the service takes. */
export const MAX_NAME_CHARS = limits.signup_name_chars;
/** The longest spoken name the service takes. */
export const MAX_SPOKEN_CHARS = limits.signup_spoken_chars;

/** How a guest says what car they drive. */
export type CarChoice = 'none' | 'saved' | 'new';

/** What the guests' form holds, photos apart. */
export interface SignupDraft {
  firstName: string;
  lastName: string;
  spokenName: string;
  car: CarChoice;
  /** The id of the saved car picked, as the select gives it ('' for none). */
  savedCar: string;
  maker: string;
  model: string;
}

export function emptyDraft(): SignupDraft {
  return {
    firstName: '',
    lastName: '',
    spokenName: '',
    car: 'new',
    savedCar: '',
    maker: '',
    model: '',
  };
}

/** What is wrong with a draft, as the service would refuse it. */
export type DraftProblem = 'first_name' | 'too_long' | 'saved_car' | 'new_car';

function tidy(text: string): string {
  return text.split(/\s+/).filter(Boolean).join(' ');
}

/** What keeps the draft from being sent, in the order of the form. */
export function draftProblems(draft: SignupDraft): DraftProblem[] {
  const problems: DraftProblem[] = [];
  if (tidy(draft.firstName) === '') problems.push('first_name');
  const long = (text: string, max: number) => [...tidy(text)].length > max;
  if (
    long(draft.firstName, MAX_NAME_CHARS) ||
    long(draft.lastName, MAX_NAME_CHARS) ||
    long(draft.spokenName, MAX_SPOKEN_CHARS) ||
    (draft.car === 'new' &&
      (long(draft.maker, MAX_NAME_CHARS) || long(draft.model, MAX_NAME_CHARS)))
  ) {
    problems.push('too_long');
  }
  if (draft.car === 'saved' && draft.savedCar === '') problems.push('saved_car');
  if (draft.car === 'new' && tidy(draft.maker) === '' && tidy(draft.model) === '') {
    problems.push('new_car');
  }
  return problems;
}

/** The draft as the service takes it; empty texts become none. */
export function signupInput(draft: SignupDraft): SignupInput {
  const optional = (text: string) => (tidy(text) === '' ? null : tidy(text));
  let car: SignupCar;
  if (draft.car === 'saved') car = { kind: 'saved', id: Number(draft.savedCar) };
  else if (draft.car === 'new')
    car = { kind: 'new', maker: optional(draft.maker), model: optional(draft.model) };
  else car = { kind: 'none' };
  return {
    first_name: tidy(draft.firstName),
    last_name: optional(draft.lastName),
    spoken_name: optional(draft.spokenName),
    car,
  };
}

/** A sign-up this phone made: the token to ask after it, and the name. */
export interface KeptSignup {
  token: string;
  name: string;
}

/** Where the phone keeps its sign-ups. */
export const KEPT_KEY = 'signups';

/** The sign-ups kept, from what `localStorage` holds; nothing unreadable. */
export function readKept(stored: string | null): KeptSignup[] {
  if (stored === null) return [];
  try {
    const value: unknown = JSON.parse(stored);
    if (!Array.isArray(value)) return [];
    return value.filter(
      (item): item is KeptSignup =>
        typeof item === 'object' &&
        item !== null &&
        typeof (item as KeptSignup).token === 'string' &&
        typeof (item as KeptSignup).name === 'string',
    );
  } catch {
    return [];
  }
}

/** The sign-ups kept with a new one added, the newest last. */
export function keep(kept: KeptSignup[], added: KeptSignup): KeptSignup[] {
  return [...kept.filter((item) => item.token !== added.token), added];
}

/** The sign-ups kept once asking after `token` failed with `failure`. The
 * service forgets decided sign-ups after a while; one it no longer knows is
 * dropped without a word. Any other failure (the network) keeps it. */
export function afterStatusFailure(
  kept: KeptSignup[],
  token: string,
  failure: unknown,
): KeptSignup[] {
  if (!(failure instanceof ApiError && failure.code === 'unknown_signup')) return kept;
  return kept.filter((item) => item.token !== token);
}

/** What the page shows of a kept sign-up. */
export type KeptState = GuestSignup['state'];

/** Whether to ask the service again: something still waits. */
export function stillWaiting(states: KeptState[]): boolean {
  return states.some((state) => state === 'pending');
}

/** The link of the sign-up page with `key`, at `base` (the address phones
 * reach the service at). */
export function signupLink(base: string, key: string): string {
  return `${base.replace(/\/$/, '')}/signup?key=${encodeURIComponent(key)}`;
}

/** The link of the phone view, which a guest opens once signed up: the
 * view with its settings at their defaults, asking for the lanes. */
export function phoneViewLink(): string {
  return viewUrl({ ...viewFromPreset({}), design: builtinViewId('phone') });
}

/** The address of the QR code of the Wi-Fi for `key`. */
export function wifiQrUrl(key: string): string {
  return `/api/signup/wifi-qr?key=${encodeURIComponent(key)}`;
}

/** The address of a QR code of `text`. */
export function qrUrl(text: string): string {
  return `/api/qr?text=${encodeURIComponent(text)}`;
}
