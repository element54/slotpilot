// What displays show: presets, the address they reach the service at, the
// sample race of previews and the slide show.

import { ProfilesApi } from './profiles';
import type { Schemas } from './schemas';

/** The address displays and phones reach the service at, for links and QR
 * codes: fixed by administrators, or worked out by the service (`null`
 * with the reason if it found none). */
export type DisplayAddress = Schemas['DisplayAddress'];

/** Why the service found no address other devices reach it at. */
export type NoDisplayAddress = Schemas['NoDisplayAddress'];

/** A saved race view: `settings` as `presetSettings` in views/route.ts
 * writes them. */
export type Preset = Schemas['Preset'];

/** The sample race built into the service, which a display replays for
 * itself as result 0 (`replay=0`), and its scenes with where its replay
 * shows them. */
export type PreviewSample = Schemas['PreviewSample'];
export type PreviewScene = Schemas['PreviewScene'];

/** Where the service draws `text` as a QR code (SVG). */
export function qrUrl(text: string): string {
  return `/api/qr?${new URLSearchParams({ text })}`;
}

/** What the slide show of idle race views shows, with its settings and own
 * images; from `GET /api/slideshow`. */
export type Slideshow = Schemas['Slideshow'];
/** Which slides the slide show shows in which order, and its times. */
export type SlideshowSettings = Schemas['SlideshowSettings'];
export type SlideKind = Schemas['SlideKind'];
export type SlideChoice = Schemas['SlideChoice'];
export type SlideImage = Schemas['SlideImage'];
/** The guests' sign-up as the slide show has it: the key of the opening
 * and the Wi-Fi's name, while it is open and its slide is on. */
export type SignupSlide = Schemas['SignupSlide'];

/** One of the latest races, with its podium and best lap. */
export type RecentResult = Schemas['RecentResult'];
export type PodiumPlace = Schemas['PodiumPlace'];
/** Who leads the statistics in what. */
export type Highlight = Schemas['Highlight'];
export type SlideSeries = Schemas['SlideSeries'];

export class DisplaysApi extends ProfilesApi {
  /** Every preset, sorted by name; needs no login. */
  presets(): Promise<Preset[]> {
    return this.request('GET', '/api/presets');
  }

  /** The address displays reach the service at; needs no login. */
  displayAddress(): Promise<DisplayAddress> {
    return this.request('GET', '/api/display-address');
  }

  /** One preset; needs no login, for displays. */
  preset(slug: string): Promise<Preset> {
    return this.request('GET', `/api/presets/${encodeURIComponent(slug)}`);
  }

  /** Saves a new preset; its slug comes from the name. */
  createPreset(name: string, settings: Record<string, unknown>): Promise<Preset> {
    return this.request('POST', '/api/presets', {
      name,
      settings,
    } satisfies Schemas['PresetInput']);
  }

  /** Changes name and settings, and whether the menu lists the preset if
   * `inMenu` is given (else that stays); the slug, and so the link, stays. */
  updatePreset(
    slug: string,
    name: string,
    settings: Record<string, unknown>,
    inMenu?: boolean,
  ): Promise<Preset> {
    return this.request('PUT', `/api/presets/${encodeURIComponent(slug)}`, {
      name,
      settings,
      ...(inMenu === undefined ? {} : { in_menu: inMenu }),
    } satisfies Schemas['PresetInput']);
  }

  deletePreset(slug: string): Promise<void> {
    return this.request('DELETE', `/api/presets/${encodeURIComponent(slug)}`);
  }

  /** The sample race to preview race views with and its scenes; needs no
   * login. */
  previewSample(): Promise<PreviewSample> {
    return this.request('GET', '/api/preview/sample');
  }

  /** What the slide show shows, with the records of the track `track`
   * (the chosen one's id), if given. */
  slideshow(track?: string | null): Promise<Slideshow> {
    const query = track ? `?track=${encodeURIComponent(track)}` : '';
    return this.request('GET', `/api/slideshow${query}`);
  }

  /** Changes which slides the slide show shows and its times (race
   * control). */
  setSlideshowSettings(settings: SlideshowSettings): Promise<SlideshowSettings> {
    return this.request(
      'PUT',
      '/api/slideshow/settings',
      settings satisfies Schemas['SlideshowSettings'],
    );
  }

  /** Adds an image to the slide show, after the others (race control). */
  addSlideshowImage(image: Blob): Promise<SlideImage> {
    return this.send('POST', '/api/slideshow/images', {
      headers: { 'Content-Type': image.type || 'application/octet-stream' },
      body: image,
    });
  }

  deleteSlideshowImage(id: number): Promise<void> {
    return this.request('DELETE', `/api/slideshow/images/${id}`);
  }
}
