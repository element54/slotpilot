// Speech output of a race view: the service speaks a text into a WAV file
// (offline, Piper or eSpeak NG), the browser of the display plays it.
// Announcements play one after the other, never on top of each other.

import { announcementText } from './announcements'
import type { Language, MessageKey, Params } from './i18n'
import type { Announcement, SessionKind } from './protocol'

/** A lap time as spoken: seconds with two decimals in the language's
 * notation, e.g. `4,32` in German. */
export function spokenTime(ms: number, language: Language): string {
  return new Intl.NumberFormat(language, {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
    useGrouping: false,
  }).format(ms / 1_000)
}

/** What a display says for a race event; the same texts as the notices,
 * plus every lap time. `name(lane)` is how to say a lane's driver. */
export function spokenText(
  event: Announcement,
  name: (lane: number) => string,
  t: (key: MessageKey, params?: Params) => string,
  language: Language,
  session: SessionKind = 'race',
): string | null {
  const time = (ms: number) => spokenTime(ms, language)
  if (event.kind === 'lap_completed') {
    return t('speech.lap_time', { name: name(event.lane), time: time(event.time_ms) })
  }
  if (event.kind === 'meeting_over' && event.winner !== null) {
    const winner = event.winner.spoken_name ?? event.winner.name
    return t('announce.race_over_winner', { name: winner })
  }
  return announcementText(event, name, t, time, session)
}

/** Where the service speaks `text`; `voice` `null`: the language's default. */
export function speechUrl(language: Language, voice: string | null, text: string): string {
  const params = new URLSearchParams({ lang: language })
  if (voice !== null) params.set('voice', voice)
  params.set('text', text)
  return `/api/speech?${params}`
}

/** A sound that is loading or loaded. `play` resolves once it has ended or
 * failed. */
export interface Clip {
  play(): Promise<void>
  /** Stops it and frees it; it will not play. */
  stop(): void
}

/** The most announcements that wait; older ones are dropped, since a late
 * announcement is worse than none. */
export const MAX_WAITING = 5

/** Plays clips one after the other. Each starts loading when it is queued,
 * so the next one is ready when the one before ends. */
export class SpeechQueue {
  #load: (url: string) => Clip
  #waiting: Clip[] = []
  #playing: Clip | null = null
  #max: number

  constructor(load: (url: string) => Clip, max = MAX_WAITING) {
    this.#load = load
    this.#max = max
  }

  push(url: string) {
    this.pushClip(this.#load(url))
  }

  /** Queues a clip made elsewhere, e.g. a tone followed by speech. */
  pushClip(clip: Clip) {
    this.#waiting.push(clip)
    while (this.#waiting.length > this.#max) this.#waiting.shift()?.stop()
    if (this.#playing === null) void this.#next()
  }

  /** Stops what plays and drops what waits. */
  clear() {
    for (const clip of this.#waiting) clip.stop()
    this.#waiting = []
    this.#playing?.stop()
  }

  async #next() {
    const clip = this.#waiting.shift()
    if (clip === undefined) return
    this.#playing = clip
    try {
      await clip.play()
    } finally {
      if (this.#playing === clip) this.#playing = null
    }
    if (this.#playing === null) await this.#next()
  }
}

/** The longest an announcement may take before the next one plays. */
const CLIP_TIMEOUT_MS = 15_000

/** A clip played by an `<audio>` element of the browser. */
export function audioClip(url: string): Clip {
  const audio = new Audio()
  audio.preload = 'auto'
  audio.src = url
  let finish = () => {}
  return {
    play: () =>
      new Promise<void>((resolve) => {
        const timer = setTimeout(() => finish(), CLIP_TIMEOUT_MS)
        finish = () => {
          clearTimeout(timer)
          resolve()
        }
        audio.onended = () => finish()
        audio.onerror = () => finish()
        audio.play().catch(() => finish())
      }),
    stop: () => {
      audio.pause()
      audio.removeAttribute('src')
      audio.load()
      finish()
    },
  }
}
