// Service settings administrators change: logins, results, printouts,
// the browser opened after the start and the address for displays.

import type { Schemas } from './schemas';
import { SpeechApi } from './speech';

/** How long a login may be set to last, in hours: 1 hour to 30 days. */
export const MIN_SESSION_LIFETIME_H = 1;
export const MAX_SESSION_LIFETIME_H = 30 * 24;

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
/** Where the logos of printouts are served, each with a version, or
 * `null`: the logo for printouts (`logo`) and that of the chosen track
 * profile (`track_logo`, as the snapshot's `track.logo`). */
export type PrintSettings = Schemas['PrintSettings'];

/** Where anyone reads the logo for printouts; `version` (from
 * `PrintSettings.logo`) makes the address change with the file. */
export function printLogoUrl(version?: string): string {
  const url = '/api/print-logo';
  return version === undefined ? url : `${url}?v=${encodeURIComponent(version)}`;
}
/** The range of the threshold for outliers of the consistency rating, in
 * percent slower than the driver's median lap. */
export const MIN_OUTLIER_PERCENT = 1;
export const MAX_OUTLIER_PERCENT = 1000;

/** The address for displays as administrators set it (`fixed`, `null`:
 * worked out), with the one the service works out right now. */
export type DisplayAddressSettings = Schemas['DisplayAddressSettings'];

/** The address for displays to keep; `null`: worked out by the service.
 * The UI always sends it. */
export type DisplayAddressInput = Required<Schemas['DisplayAddressInput']>;

export class SettingsApi extends SpeechApi {
  /** The service settings (administrators only). */
  settings(): Promise<Settings> {
    return this.request('GET', '/api/settings');
  }

  /** Changes the service settings (administrators only). */
  setSettings(settings: Settings): Promise<Settings> {
    return this.request('PUT', '/api/settings', settings);
  }

  /** How saved results are worked out (administrators only). */
  resultSettings(): Promise<ResultSettings> {
    return this.request('GET', '/api/settings/results');
  }

  /** Changes how saved results are worked out (administrators only). */
  setResultSettings(settings: ResultSettings): Promise<ResultSettings> {
    return this.request(
      'PUT',
      '/api/settings/results',
      settings satisfies Schemas['ResultSettings'],
    );
  }

  /** Where the logo for printouts and that of the chosen track profile
   * are served (anyone). */
  printSettings(): Promise<PrintSettings> {
    return this.request('GET', '/api/settings/print');
  }

  /** Replaces the logo for printouts with the image `file`, sent as it is
   * (administrators only). */
  putPrintLogo(file: Blob): Promise<PrintSettings> {
    return this.send('PUT', '/api/print-logo', {
      headers: { 'Content-Type': file.type || 'application/octet-stream' },
      body: file,
    });
  }

  /** Deletes the logo for printouts; none is no error (administrators
   * only). */
  deletePrintLogo(): Promise<PrintSettings> {
    return this.request('DELETE', '/api/print-logo');
  }

  /** What opens in a browser after the service starts (administrators
   * only). */
  browserSettings(): Promise<BrowserSettings> {
    return this.request('GET', '/api/settings/browser');
  }

  setBrowserSettings(settings: BrowserSettings): Promise<BrowserSettings> {
    return this.request('PUT', '/api/settings/browser', settings);
  }

  /** The address for displays, fixed or worked out (administrators
   * only). */
  displayAddressSettings(): Promise<DisplayAddressSettings> {
    return this.request('GET', '/api/settings/display-address');
  }

  setDisplayAddressSettings(input: DisplayAddressInput): Promise<DisplayAddressSettings> {
    return this.request('PUT', '/api/settings/display-address', input);
  }
}
