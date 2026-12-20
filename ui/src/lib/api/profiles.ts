// Track and race profiles, with the logos of track profiles.

import type { Profile, RaceFile, TrackFile } from '../profiles';
import { RosterApi } from './roster';

export class ProfilesApi extends RosterApi {
  /** Imports a profile file under `id`; without `replace`, an existing id
   * is refused with `profile_exists`. */
  importProfile(
    kind: 'tracks' | 'races',
    id: string,
    profile: unknown,
    replace: boolean,
  ): Promise<Profile<TrackFile | RaceFile>> {
    return this.request('POST', `/api/${kind}/import`, { id, profile, replace });
  }

  /** Every usable track profile, sorted by name. */
  tracks(): Promise<Profile<TrackFile>[]> {
    return this.request('GET', '/api/tracks');
  }

  track(id: string): Promise<Profile<TrackFile>> {
    return this.request('GET', `/api/tracks/${encodeURIComponent(id)}`);
  }

  /** Creates a track profile (administrators only); its id comes from the
   * name. With `logoFrom`, it gets the logo of that profile (a copy's). */
  createTrack(track: TrackFile, logoFrom: string | null = null): Promise<Profile<TrackFile>> {
    const query = logoFrom === null ? '' : `?logo_from=${encodeURIComponent(logoFrom)}`;
    return this.request('POST', `/api/tracks${query}`, track);
  }

  /** Replaces the track profile's logo with `logo` (JPEG, PNG, WebP or SVG). */
  uploadTrackLogo(id: string, logo: Blob): Promise<Profile<TrackFile>> {
    return this.send('PUT', `/api/tracks/${encodeURIComponent(id)}/logo`, {
      headers: { 'Content-Type': logo.type || 'application/octet-stream' },
      body: logo,
    });
  }

  deleteTrackLogo(id: string): Promise<void> {
    return this.request('DELETE', `/api/tracks/${encodeURIComponent(id)}/logo`);
  }

  /** The track profile's file to download, with its logo embedded. */
  exportTrack(id: string): Promise<TrackFile> {
    return this.request('GET', `/api/tracks/${encodeURIComponent(id)}/export.json`);
  }

  updateTrack(id: string, track: TrackFile): Promise<Profile<TrackFile>> {
    return this.request('PUT', `/api/tracks/${encodeURIComponent(id)}`, track);
  }

  deleteTrack(id: string): Promise<void> {
    return this.request('DELETE', `/api/tracks/${encodeURIComponent(id)}`);
  }

  /** Every usable race profile, sorted by name. */
  races(): Promise<Profile<RaceFile>[]> {
    return this.request('GET', '/api/races');
  }

  race(id: string): Promise<Profile<RaceFile>> {
    return this.request('GET', `/api/races/${encodeURIComponent(id)}`);
  }

  /** Creates a race profile; its id comes from the name. */
  createRace(race: RaceFile): Promise<Profile<RaceFile>> {
    return this.request('POST', '/api/races', race);
  }

  updateRace(id: string, race: RaceFile): Promise<Profile<RaceFile>> {
    return this.request('PUT', `/api/races/${encodeURIComponent(id)}`, race);
  }

  deleteRace(id: string): Promise<void> {
    return this.request('DELETE', `/api/races/${encodeURIComponent(id)}`);
  }
}
