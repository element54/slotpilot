// Service settings administrators change: logins, results, printouts,
// the browser opened after the start and the address for displays.

import { limits } from '../limits';
import type { Schemas } from './schemas';

/** How long a login may be set to last, in hours: 1 hour to 30 days. */
export const MIN_SESSION_LIFETIME_H = limits.session_lifetime_hours_min;
export const MAX_SESSION_LIFETIME_H = limits.session_lifetime_hours_max;

/** Service settings that administrators change: how long a new login
 * lasts, in hours, and whether race control is open to everyone without a
 * login. The UI always sends both. */
export type Settings = Required<Schemas['LoginSettings']>;

/** What the service opens in a browser on its machine after the start:
 * every target once, in order; an empty list opens nothing. */
export type BrowserSettings = Schemas['BrowserSettings'];
/** A page that opens after the start: the start page, or a preset by its
 * slug. */
export type BrowserTarget = Schemas['BrowserTarget'];
/** How saved results are worked out when shown. */
export type ResultSettings = Schemas['ResultSettings'];

/** What goes into the lap log. */
export type LapLogSettings = Schemas['LapLogSettings'];
/** Where the logos of printouts are served, each with a version, or
 * `null`: the logo for printouts (`logo`) and that of the chosen track
 * profile (`track_logo`, as the snapshot's `track.logo`). */
export type PrintSettings = Schemas['PrintSettings'];

/** The range of the threshold for outliers of the consistency rating, in
 * percent slower than the driver's median lap. */
export const MIN_OUTLIER_PERCENT = limits.outlier_percent_min;
export const MAX_OUTLIER_PERCENT = limits.outlier_percent_max;

/** The address for displays as administrators set it (`fixed`, `null`:
 * worked out), with the one the service works out right now. */
export type DisplayAddressSettings = Schemas['DisplayAddressSettings'];

/** The address for displays to keep; `null`: worked out by the service.
 * The UI always sends it. */
export type DisplayAddressInput = Required<Schemas['DisplayAddressInput']>;
