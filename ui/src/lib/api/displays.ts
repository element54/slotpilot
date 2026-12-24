// What displays show: presets, the address they reach the service at, the
// sample race of previews and the slide show.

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
/** A fun fact: a kind with its values; `factText` puts it in words. */
export type FunFact = Schemas['FunFact'];
export type FactComparison = Schemas['FactComparison'];
/** A question about a fun fact with its answers; `quizText` puts it in
 * words. */
export type Quiz = Schemas['Quiz'];
export type QuizSlide = Schemas['QuizSlide'];
