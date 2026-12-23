// Drivers, teams and cars with their photos and melodies, their import and
// export, and the guests' sign-up.

import { limits } from '../limits';
import type { RosterKind } from '../transfer';
import { ApiError } from './errors';
import type { Schemas } from './schemas';

/** The largest photo the service takes, in bytes. */
export const MAX_PHOTO_BYTES = limits.photo_bytes;

/** A driver as its form edits it. The service takes `spoken_name` (and
 * the fields of cars and teams below) missing too; the UI always sends
 * them all, but `guest` only where it is meant to change: a driver saved
 * without it stays a guest or a regular driver. */
export type DriverInput = Required<Omit<Schemas['DriverInput'], 'guest'>> &
  Pick<Schemas['DriverInput'], 'guest'>;

/** A driver; `photo` is where the photo is served, `null` without one. */
export type Driver = Schemas['Driver'];

/** When a driver last drove. */
export type LastDriven = Schemas['LastDriven'];

/** A team as its form edits it; `members` are driver ids in the order
 * they usually drive. */
export type TeamInput = Required<Schemas['TeamInput']>;
export type Team = Schemas['Team'];

export type CarInput = Required<Schemas['CarInput']>;
export type Car = Schemas['Car'];
export type SignupDesk = Schemas['SignupDesk'];
export type Signup = Schemas['Signup'];
export type SignupOverview = Schemas['SignupOverview'];
export type SignupCar = Schemas['SignupCar'];
export type SignupInput = Schemas['SignupInput'];
export type SignupForm = Schemas['SignupForm'];
export type SignupCarChoice = Schemas['SignupCarChoice'];
export type SignedUp = Schemas['SignedUp'];
export type GuestSignup = Schemas['GuestSignup'];
export type Wifi = Schemas['Wifi'];
export type SignupDecision = Schemas['SignupDecision'];

/** What the QR codes of the guests' sign-up carry while it is open, for
 * displays: the key of the opening and the Wi-Fi's name, whatever the
 * slide show's settings; from `GET /api/signup/codes`. */
export type SignupCodes = Schemas['SignupCodes'];

/** Where drivers or cars are exported: JSON (drivers with photos), or
 * CSV. */
export function rosterExportUrl(kind: RosterKind, format: 'json' | 'csv'): string {
  return `/api/${kind}/export.${format}`;
}

/** A driver of a drivers file and who they are here, before the import. */
export type DriverImportEntry = Schemas['DriverImportEntry'];
/** What becomes of one of them. */
export type DriverImportDecision = Schemas['DriverImportDecision'];

/** How a roster import went. */
export type ImportCounts = Schemas['ImportCounts'];
