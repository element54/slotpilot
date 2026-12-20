// Drivers, teams and cars with their photos and melodies, their import and
// export, and the guests' sign-up.

import type { RosterKind } from '../transfer';
import { ApiError } from './errors';
import type { Schemas } from './schemas';
import { UsersApi } from './users';

/** The largest photo the service takes, in bytes. */
export const MAX_PHOTO_BYTES = 25 * 1024 * 1024;

/** A driver as its form edits it. The service takes `spoken_name` (and
 * the fields of cars and teams below) missing too; the UI always sends
 * them all. */
export type DriverInput = Required<Schemas['DriverInput']>;

/** A driver; `photo` is where the photo is served, `null` without one. */
export type Driver = Schemas['Driver'];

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

/** How a roster import went. */
export type ImportCounts = Schemas['ImportCounts'];

export class RosterApi extends UsersApi {
  drivers(): Promise<Driver[]> {
    return this.request('GET', '/api/drivers');
  }

  createDriver(driver: DriverInput): Promise<Driver> {
    return this.request('POST', '/api/drivers', driver);
  }

  updateDriver(id: number, driver: DriverInput): Promise<Driver> {
    return this.request('PUT', `/api/drivers/${id}`, driver);
  }

  deleteDriver(id: number): Promise<void> {
    return this.request('DELETE', `/api/drivers/${id}`);
  }

  /** Replaces the driver's photo with `photo` (JPEG, PNG, WebP or SVG). */
  uploadPhoto(id: number, photo: Blob): Promise<Driver> {
    return this.send('PUT', `/api/drivers/${id}/photo`, {
      headers: { 'Content-Type': photo.type || 'application/octet-stream' },
      body: photo,
    });
  }

  deletePhoto(id: number): Promise<void> {
    return this.request('DELETE', `/api/drivers/${id}/photo`);
  }

  /** Sends a driver's winner melody as it is. */
  uploadMelody(id: number, melody: Blob): Promise<Driver> {
    return this.send('PUT', `/api/drivers/${id}/melody`, {
      headers: { 'Content-Type': melody.type || 'application/octet-stream' },
      body: melody,
    });
  }

  deleteMelody(id: number): Promise<void> {
    return this.request('DELETE', `/api/drivers/${id}/melody`);
  }

  teams(): Promise<Team[]> {
    return this.request('GET', '/api/teams');
  }

  createTeam(team: TeamInput): Promise<Team> {
    return this.request('POST', '/api/teams', team);
  }

  updateTeam(id: number, team: TeamInput): Promise<Team> {
    return this.request('PUT', `/api/teams/${id}`, team);
  }

  deleteTeam(id: number): Promise<void> {
    return this.request('DELETE', `/api/teams/${id}`);
  }

  /** Sends a team's winner melody as it is. */
  uploadTeamMelody(id: number, melody: Blob): Promise<Team> {
    return this.send('PUT', `/api/teams/${id}/melody`, {
      headers: { 'Content-Type': melody.type || 'application/octet-stream' },
      body: melody,
    });
  }

  deleteTeamMelody(id: number): Promise<void> {
    return this.request('DELETE', `/api/teams/${id}/melody`);
  }

  cars(): Promise<Car[]> {
    return this.request('GET', '/api/cars');
  }

  createCar(car: CarInput): Promise<Car> {
    return this.request('POST', '/api/cars', car);
  }

  updateCar(id: number, car: CarInput): Promise<Car> {
    return this.request('PUT', `/api/cars/${id}`, car);
  }

  deleteCar(id: number): Promise<void> {
    return this.request('DELETE', `/api/cars/${id}`);
  }

  /** Replaces the car's image with `image` (JPEG, PNG, WebP or SVG). */
  uploadCarPhoto(id: number, image: Blob): Promise<Car> {
    return this.send('PUT', `/api/cars/${id}/photo`, {
      headers: { 'Content-Type': image.type || 'application/octet-stream' },
      body: image,
    });
  }

  deleteCarPhoto(id: number): Promise<void> {
    return this.request('DELETE', `/api/cars/${id}/photo`);
  }

  /** Adds the drivers of a drivers file, or the cars of a cars file;
   * clashing names in `replace` are replaced, other clashes skipped. */
  importRoster(kind: RosterKind, file: unknown, replace: string[]): Promise<ImportCounts> {
    return this.request('POST', `/api/${kind}/import`, { file, replace });
  }

  /** The sign-up desk and the sign-ups (race control). */
  signups(): Promise<SignupOverview> {
    return this.request('GET', '/api/signups');
  }

  /** Opens the sign-up for `hours` with a new key. */
  openSignup(hours: number): Promise<SignupDesk> {
    return this.request('POST', '/api/signups/open', {
      hours,
    } satisfies Schemas['SignupOpening']);
  }

  closeSignup(): Promise<SignupDesk> {
    return this.request('POST', '/api/signups/close');
  }

  /** Sets the Wi-Fi shown beside the sign-up's link, or none (administrators). */
  setSignupWifi(wifi: Wifi | null): Promise<SignupDesk> {
    return this.request('PUT', '/api/signups/wifi', { wifi } satisfies Schemas['SignupWifi']);
  }

  /** Accepts, merges or rejects a sign-up. */
  decideSignup(id: number, decision: SignupDecision): Promise<Signup> {
    return this.request('POST', `/api/signups/${id}/decide`, decision);
  }

  /** What the guests' sign-up form offers, with the key of the link. */
  signupForm(key: string): Promise<SignupForm> {
    return this.request('GET', `/api/signup?key=${encodeURIComponent(key)}`);
  }

  /** Signs a guest up, with their photo and their new car's, if any. */
  signUp(
    key: string,
    input: SignupInput,
    photo: Blob | null,
    carPhoto: Blob | null,
  ): Promise<SignedUp> {
    const form = new FormData();
    form.append('data', new Blob([JSON.stringify(input)], { type: 'application/json' }));
    if (photo) form.append('photo', photo, 'photo');
    if (carPhoto) form.append('car_photo', carPhoto, 'car');
    return this.send('POST', `/api/signup?key=${encodeURIComponent(key)}`, { body: form });
  }

  /** What the sign-up's QR codes carry while it is open; needs no login,
   * for displays. `null` while it is closed. */
  async signupCodes(): Promise<SignupCodes | null> {
    try {
      return await this.request('GET', '/api/signup/codes');
    } catch (error) {
      if (error instanceof ApiError && error.code === 'signup_closed') return null;
      throw error;
    }
  }

  /** What became of a guest's sign-up, by its token. */
  signupStatus(token: string): Promise<GuestSignup> {
    return this.request('GET', `/api/signup/status?token=${encodeURIComponent(token)}`);
  }
}
