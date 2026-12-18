// Short tones made in the browser, for the start lights and the signal
// tones of race events: no files and no network needed.

import type { Clip } from './speech';
import type { LightsTone } from './startLights';
import type { Tone } from './views/signals';

let context: AudioContext | null = null;

/** Plays a beep of `hz` for `seconds`. Browsers allow it only after a click
 * on the page, as for speech. */
export function beep(hz: number, seconds: number): void {
  context ??= new AudioContext();
  const at = context.currentTime;
  const oscillator = context.createOscillator();
  const gain = context.createGain();
  oscillator.type = 'sine';
  oscillator.frequency.value = hz;
  // Fade in and out quickly so the beep does not click.
  gain.gain.setValueAtTime(0, at);
  gain.gain.linearRampToValueAtTime(0.4, at + 0.01);
  gain.gain.setValueAtTime(0.4, at + seconds - 0.03);
  gain.gain.linearRampToValueAtTime(0, at + seconds);
  oscillator.connect(gain).connect(context.destination);
  oscillator.start(at);
  oscillator.stop(at + seconds);
}

/** The tone of the start lights: a short low beep for each step of the
 * countdown, a longer high one for the start, and for a Le Mans start a
 * loud horn the drivers hear from where they stand. */
export function lightsBeep(tone: LightsTone): void {
  if (tone === 'step') beep(660, 0.15);
  else if (tone === 'go') beep(1320, 0.6);
  else {
    context ??= new AudioContext();
    const start = context.currentTime + 0.01;
    for (const note of LE_MANS_HORN) playNote(context, note, start);
  }
}

/** Two square waves a third apart, held for over a second: louder than
 * any beep and unlike the other tones. */
const LE_MANS_HORN: Note[] = [
  { hz: 784, at: 0, length: 1.2, wave: 'square', volume: 0.3 },
  { hz: 988, at: 0, length: 1.2, wave: 'square', volume: 0.3 },
];

/** One note of a signal tone; times in seconds from its start. */
interface Note {
  hz: number;
  at: number;
  length: number;
  wave?: OscillatorType;
  volume?: number;
  /** Whether it dies away like a struck bell, rather than ending flat. */
  ring?: boolean;
}

/** The notes of each signal tone of a race event. */
const signalNotes: Record<Tone, Note[]> = {
  // A short quiet tick, for every lap.
  click: [{ hz: 2_000, at: 0, length: 0.03, wave: 'triangle', volume: 0.25 }],
  // A rising double tone.
  best: [
    { hz: 880, at: 0, length: 0.09 },
    { hz: 1_175, at: 0.1, length: 0.14 },
  ],
  // Higher, brighter and with a third note.
  fastest: [
    { hz: 988, at: 0, length: 0.08, wave: 'triangle', volume: 0.5 },
    { hz: 1_319, at: 0.09, length: 0.08, wave: 'triangle', volume: 0.5 },
    { hz: 1_760, at: 0.18, length: 0.2, wave: 'triangle', volume: 0.5 },
  ],
  // A struck bell: a tone with an inharmonic overtone, dying away.
  bell: [
    { hz: 1_046, at: 0, length: 1.2, ring: true, volume: 0.45 },
    { hz: 2_887, at: 0, length: 0.6, ring: true, volume: 0.15 },
  ],
  // Two notes up, for a driver at the finish.
  finish: [
    { hz: 784, at: 0, length: 0.1, wave: 'triangle' },
    { hz: 1_046, at: 0.11, length: 0.3, wave: 'triangle' },
  ],
  // A short fanfare for the end of a race or heat.
  fanfare: [
    { hz: 523, at: 0, length: 0.1, wave: 'square', volume: 0.12 },
    { hz: 659, at: 0.12, length: 0.1, wave: 'square', volume: 0.12 },
    { hz: 784, at: 0.24, length: 0.1, wave: 'square', volume: 0.12 },
    { hz: 1_046, at: 0.36, length: 0.5, wave: 'square', volume: 0.12 },
  ],
  // Two low falling beeps.
  warning: [
    { hz: 440, at: 0, length: 0.18, wave: 'sawtooth', volume: 0.15 },
    { hz: 330, at: 0.22, length: 0.3, wave: 'sawtooth', volume: 0.15 },
  ],
};

/** The pause after a tone before speech follows, in seconds. */
const AFTER_TONE_S = 0.1;

/** The signal tone `tone` as a clip, to queue with speech. Browsers play it
 * only after a click on the page. */
export function toneClip(tone: Tone): Clip {
  const notes = signalNotes[tone];
  let oscillators: OscillatorNode[] = [];
  let finish = () => {};
  return {
    play: () =>
      new Promise<void>((resolve) => {
        context ??= new AudioContext();
        const audio = context;
        void audio.resume();
        const start = audio.currentTime + 0.01;
        oscillators = notes.map((note) => playNote(audio, note, start));
        const seconds = Math.max(...notes.map((note) => note.at + note.length)) + AFTER_TONE_S;
        const timer = setTimeout(() => finish(), seconds * 1_000);
        finish = () => {
          clearTimeout(timer);
          resolve();
        };
      }),
    stop: () => {
      for (const oscillator of oscillators) oscillator.stop();
      oscillators = [];
      finish();
    },
  };
}

/** The tones of the warning of a lost connection (`connectionAlarm.ts`). */
export type AlertTone = 'armed' | 'lost' | 'restored';

const alertNotes: Record<AlertTone, Note[]> = {
  // One short soft note: the chaos button is armed.
  armed: [{ hz: 880, at: 0, length: 0.12, volume: 0.25 }],
  // A loud high-low siren, three times: the connection is lost.
  lost: [0, 1, 2].flatMap((round) => [
    { hz: 1_200, at: round * 0.5, length: 0.22, wave: 'square' as const, volume: 0.3 },
    { hz: 800, at: round * 0.5 + 0.24, length: 0.22, wave: 'square' as const, volume: 0.3 },
  ]),
  // Two notes up: the connection is back.
  restored: [
    { hz: 660, at: 0, length: 0.1, wave: 'triangle' },
    { hz: 990, at: 0.12, length: 0.2, wave: 'triangle' },
  ],
};

/** Lets the page play tones from now on: browsers allow it only once a
 * touch or a key unlocked the audio, so call it while handling one. */
export function unlockAudio(): void {
  context ??= new AudioContext();
  void context.resume();
}

/** Plays a tone of the warning of a lost connection, whatever the
 * display's sound settings say: it is a warning. Silent until a touch
 * unlocked the audio (`unlockAudio`). */
export function alertTone(tone: AlertTone): void {
  context ??= new AudioContext();
  const audio = context;
  // A phone may have suspended the audio, e.g. after a call.
  void audio.resume();
  const start = audio.currentTime + 0.01;
  for (const note of alertNotes[tone]) playNote(audio, note, start);
}

function playNote(audio: AudioContext, note: Note, start: number): OscillatorNode {
  const at = start + note.at;
  const end = at + note.length;
  const volume = note.volume ?? 0.35;
  const oscillator = audio.createOscillator();
  const gain = audio.createGain();
  oscillator.type = note.wave ?? 'sine';
  oscillator.frequency.value = note.hz;
  // Fade in quickly so the note does not click.
  gain.gain.setValueAtTime(0, at);
  gain.gain.linearRampToValueAtTime(volume, at + 0.005);
  if (note.ring) {
    gain.gain.exponentialRampToValueAtTime(0.0001, end);
  } else {
    gain.gain.setValueAtTime(volume, Math.max(at + 0.005, end - 0.02));
    gain.gain.linearRampToValueAtTime(0, end);
  }
  oscillator.connect(gain).connect(audio.destination);
  oscillator.start(at);
  oscillator.stop(end);
  return oscillator;
}
