// Winner melodies: a sound file per driver or saved team that the race
// views play instead of the fanfare when it wins. The file is sent as it
// is (MP3, Ogg or WAV, at most 2 MB); the service checks it again by its
// first bytes. It plays for at most 15 s, fading out at the end.

import { limits } from './limits';
import type { Announcement, Podium } from './protocol';
import type { Clip } from './speech';

/** The largest melody the service takes: 2 MiB. */
export const MAX_MELODY_BYTES = limits.melody_bytes;

/** How long a melody plays at most, in seconds. */
export const MELODY_SECONDS = 15;

/** How long it fades out before it ends, in seconds. */
export const FADE_SECONDS = 3;

/** What a file input offers to choose. */
export const MELODY_ACCEPT =
  'audio/mpeg,audio/mp3,.mp3,audio/ogg,.ogg,.oga,audio/wav,audio/x-wav,audio/wave,.wav';

/** How many bytes of a file `melodyKind` looks at. */
const HEAD_BYTES = 12;

export type MelodyKind = 'mp3' | 'ogg' | 'wav';

const startsWith = (head: Uint8Array, text: string, offset = 0) =>
  [...text].every((char, i) => head[offset + i] === char.charCodeAt(0));

/** The kind of sound file `head` (its first bytes) begins, as the service
 * tells it: MP3 with an ID3 tag or an MPEG layer III frame, Ogg, WAV;
 * `null` for anything else. */
export function melodyKind(head: Uint8Array): MelodyKind | null {
  if (startsWith(head, 'ID3')) return 'mp3';
  if (head.length >= 2 && head[0] === 0xff) {
    const second = head[1];
    const sync = (second & 0xe0) === 0xe0;
    const versionKnown = ((second >> 3) & 0b11) !== 0b01;
    const layerThree = ((second >> 1) & 0b11) === 0b01;
    if (sync && versionKnown && layerThree) return 'mp3';
  }
  if (startsWith(head, 'OggS')) return 'ogg';
  if (startsWith(head, 'RIFF') && startsWith(head, 'WAVE', 8)) return 'wav';
  return null;
}

/** Why a file cannot be a melody. */
export type MelodyProblem = 'too_large' | 'unsupported';

/** What is wrong with `file` as a melody, if anything: too large, or no
 * MP3, Ogg or WAV file by its first bytes. */
export async function melodyProblem(file: Blob): Promise<MelodyProblem | null> {
  if (file.size > MAX_MELODY_BYTES) return 'too_large';
  const head = new Uint8Array(await file.slice(0, HEAD_BYTES).arrayBuffer());
  return melodyKind(head) === null ? 'unsupported' : null;
}

/** The text key of a melody's problem. */
export function melodyProblemKey(
  problem: MelodyProblem,
): 'api_error.melody_too_large' | 'api_error.unsupported_melody' {
  return problem === 'too_large' ? 'api_error.melody_too_large' : 'api_error.unsupported_melody';
}

/** The volume of a melody `seconds` after it began: full, then fading
 * linearly to nothing at `MELODY_SECONDS`. */
export function melodyVolume(seconds: number): number {
  const fadeFrom = MELODY_SECONDS - FADE_SECONDS;
  if (seconds <= fadeFrom) return 1;
  if (seconds >= MELODY_SECONDS) return 0;
  return (MELODY_SECONDS - seconds) / FADE_SECONDS;
}

/** The melody a display plays for `event` instead of its fanfare: the
 * winner's own at the end of a race, mini race, qualifying or race in
 * heats, if the display plays own sounds (`own`) and the winner has one
 * (a team its own, never its starting driver's); else `null`. */
export function winnerMelody(
  event: Announcement,
  podium: Podium | null | undefined,
  own: boolean,
): string | null {
  if (!own || podium == null) return null;
  if (event.kind !== 'race_over' && event.kind !== 'meeting_over') return null;
  if (event.winner === null) return null;
  const winner = podium.entries.find((entry) => entry.position === 1 && !entry.disqualified);
  return winner?.melody ?? null;
}

/** How often the fade is updated, in ms. */
const FADE_STEP_MS = 100;

/** The melody at `url` as a clip for the speech queue: it plays until it
 * ends or `MELODY_SECONDS` have passed, fading out over the last
 * `FADE_SECONDS`, and ends at once if it cannot be played. Browsers play it
 * only after a click on the page, as speech. */
export function melodyClip(url: string): Clip {
  const audio = new Audio();
  audio.preload = 'auto';
  audio.src = url;
  let finish = () => {};
  return {
    play: () =>
      new Promise<void>((resolve) => {
        const started = Date.now();
        const fade = setInterval(() => {
          const seconds = (Date.now() - started) / 1_000;
          audio.volume = melodyVolume(seconds);
          if (seconds >= MELODY_SECONDS) finish();
        }, FADE_STEP_MS);
        finish = () => {
          clearInterval(fade);
          audio.pause();
          resolve();
        };
        audio.onended = () => finish();
        audio.onerror = () => finish();
        audio.play().catch(() => finish());
      }),
    stop: () => {
      audio.pause();
      audio.removeAttribute('src');
      audio.load();
      finish();
    },
  };
}
