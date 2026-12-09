// Which page a link opens. A race view is its design as a path and plain
// URL parameters, e.g. `/view/tv?lanes=1,3&theme=dark&lang=de&sound=on`;
// `/view` alone is the page that builds such links. A preset saved in the
// service holds the same settings as a JSON object and opens with
// `/preset/<slug>`. Everything else is race control.

import { languages, type Language } from '../i18n'
import type { Theme } from '../theme'
import { defaultSay, formatSay, parseSay, sayFrom, type SayKind } from './say'
import { defaultTones, formatTones, parseTones, tonesFrom, type ToneKind } from './signals'
import { defaultSpeed, speedFrom, type SpeedMode } from './speed'

/** The designs a race view can show, in the order the arrow keys step
 * through them. */
export const designs = [
  'tv',
  'tower',
  'cockpit',
  'analysis',
  'phone',
  'sport',
  'chrono',
  'vintage',
] as const
export type Design = (typeof designs)[number]

/** The most lanes a track can have. */
export const MAX_LANES = 8

export interface ViewSettings {
  design: Design
  /** Lane indices counted from 0, ascending; `null`: all lanes of the track. */
  lanes: number[] | null
  /** `null`: the theme saved in the browser, else the system's. */
  theme: Theme | null
  /** `null`: the language saved in the browser, else the browser's. */
  language: Language | null
  /** Whether the display speaks; it asks for a click first. */
  sound: boolean
  /** The voice's id from the service; `null`: the language's default. */
  voice: string | null
  /** The race events announced, and whether the start lights beep. */
  say: SayKind[]
  /** The race events that play a signal tone. */
  tones: ToneKind[]
  /** How speeds are shown, on lanes whose length the track profile gives. */
  speed: SpeedMode
  /** The analysis of a saved result by its id, rather than of the run
   * under way; only for the analysis, and never part of a preset. */
  result?: number
}

/** View settings while they are being chosen: the design may be missing. */
export type ViewDraft = Omit<ViewSettings, 'design'> & { design: Design | null }

export type Route =
  | { page: 'control' }
  | { page: 'view'; settings: ViewSettings }
  | { page: 'chooser'; settings: ViewDraft }
  | { page: 'preset'; slug: string }

/** Lanes counted from 1, separated by commas, as lane indices counted from
 * 0; `null` (all lanes) if none is valid. */
export function parseLanes(text: string | null): number[] | null {
  const lanes = new Set<number>()
  for (const part of (text ?? '').split(',')) {
    const trimmed = part.trim()
    if (!/^\d+$/.test(trimmed)) continue
    const number = Number(trimmed)
    if (number >= 1 && number <= MAX_LANES) lanes.add(number - 1)
  }
  return lanes.size === 0 ? null : [...lanes].sort((a, b) => a - b)
}

/** Lane indices as written in a link: counted from 1. */
export function formatLanes(lanes: number[]): string {
  return [...lanes]
    .sort((a, b) => a - b)
    .map((lane) => lane + 1)
    .join(',')
}

const isDesign = (value: string | null): value is Design =>
  (designs as readonly (string | null)[]).includes(value)
const isLanguage = (value: string | null): value is Language =>
  (languages as readonly (string | null)[]).includes(value)
const isTheme = (value: string | null): value is Theme => value === 'light' || value === 'dark'

/** The longest voice id taken from a link or preset. */
const MAX_VOICE_CHARS = 100
const voiceOrNull = (value: unknown): string | null =>
  typeof value === 'string' && value !== '' && value.length <= MAX_VOICE_CHARS ? value : null

/** The parts of `pathname` without empty ones (`/view/tv/` → `view`, `tv`). */
const pathParts = (pathname: string) => pathname.split('/').filter((part) => part !== '')

/** The page that a link with path `pathname` and query string `search`
 * opens. */
export function parseRoute(pathname: string, search: string): Route {
  const [first, second, ...more] = pathParts(pathname)
  if (first === 'preset' && second !== undefined && more.length === 0) {
    let slug: string
    try {
      slug = decodeURIComponent(second)
    } catch {
      return { page: 'control' }
    }
    return { page: 'preset', slug }
  }
  if (first !== 'view' || more.length > 0) return { page: 'control' }
  const params = new URLSearchParams(search)
  const design = second ?? null
  const theme = params.get('theme')
  const language = params.get('lang')
  const rest = {
    lanes: parseLanes(params.get('lanes')),
    theme: isTheme(theme) ? theme : null,
    language: isLanguage(language) ? language : null,
    sound: params.get('sound') === 'on',
    voice: voiceOrNull(params.get('voice')),
    say: parseSay(params.get('say')),
    tones: parseTones(params.get('tones')),
    speed: speedFrom(params.get('speed')),
  }
  if (!isDesign(design)) return { page: 'chooser', settings: { design: null, ...rest } }
  const result = Number(params.get('result') ?? '')
  return design === 'analysis' && Number.isInteger(result) && result > 0
    ? { page: 'view', settings: { design, ...rest, result } }
    : { page: 'view', settings: { design, ...rest } }
}

/** The lane choice with `lane` switched on or off, on a track with
 * `laneCount` lanes; `null` once all its lanes are chosen. */
export function toggleLane(lanes: number[] | null, lane: number, laneCount: number): number[] | null {
  const all = Array.from({ length: laneCount }, (_, index) => index)
  const chosen = new Set(lanes ?? all)
  if (chosen.has(lane)) chosen.delete(lane)
  else chosen.add(lane)
  if (all.every((index) => chosen.has(index))) return null
  return [...chosen].sort((a, b) => a - b)
}

/** The address of the page that builds links to views. */
export const CHOOSER_URL = '/view'

/** The address of the link that opens a view. */
export function viewUrl(settings: ViewSettings): string {
  const parts: string[] = []
  if (settings.lanes !== null && settings.lanes.length > 0) {
    parts.push(`lanes=${formatLanes(settings.lanes)}`)
  }
  if (settings.theme !== null) parts.push(`theme=${settings.theme}`)
  if (settings.language !== null) parts.push(`lang=${settings.language}`)
  if (settings.sound) parts.push('sound=on')
  if (settings.voice !== null) parts.push(`voice=${encodeURIComponent(settings.voice)}`)
  const say = formatSay(settings.say)
  if (say !== null) parts.push(`say=${say}`)
  const tones = formatTones(settings.tones)
  if (tones !== null) parts.push(`tones=${tones}`)
  if (settings.speed !== defaultSpeed) parts.push(`speed=${settings.speed}`)
  if (settings.design === 'analysis' && settings.result !== undefined) {
    parts.push(`result=${settings.result}`)
  }
  const path = `${CHOOSER_URL}/${settings.design}`
  return parts.length === 0 ? path : `${path}?${parts.join('&')}`
}

/** The address of the analysis of saved result `result`. */
export function analysisUrl(result: number): string {
  return `${CHOOSER_URL}/analysis?result=${result}`
}

/** The address of a saved preset. */
export function presetUrl(slug: string): string {
  return `/preset/${encodeURIComponent(slug)}`
}

/** View settings as a preset stores them: a JSON object, lanes counted
 * from 0. */
export function presetSettings(settings: ViewSettings): Record<string, unknown> {
  return {
    design: settings.design,
    lanes: settings.lanes,
    theme: settings.theme,
    language: settings.language,
    sound: settings.sound,
    voice: settings.voice,
    say: [...settings.say],
    tones: [...settings.tones],
    speed: settings.speed,
  }
}

/** The view settings of a stored preset. Presets may come from an older or
 * newer SlotPilot: missing or unknown values get their defaults, unknown
 * fields are ignored. */
export function viewFromPreset(stored: unknown): ViewSettings {
  const value = (typeof stored === 'object' && stored !== null ? stored : {}) as Record<
    string,
    unknown
  >
  const text = (key: string) => (typeof value[key] === 'string' ? (value[key] as string) : null)
  const design = text('design')
  const theme = text('theme')
  const language = text('language')
  const lanes = Array.isArray(value.lanes)
    ? [
        ...new Set(
          value.lanes.filter(
            (lane): lane is number => Number.isInteger(lane) && lane >= 0 && lane < MAX_LANES,
          ),
        ),
      ].sort((a, b) => a - b)
    : null
  return {
    design: isDesign(design) ? design : designs[0],
    lanes,
    theme: isTheme(theme) ? theme : null,
    language: isLanguage(language) ? language : null,
    sound: value.sound === true,
    voice: voiceOrNull(value.voice),
    say: Array.isArray(value.say) ? sayFrom(value.say) : [...defaultSay],
    tones: Array.isArray(value.tones) ? tonesFrom(value.tones) : [...defaultTones],
    speed: speedFrom(value.speed),
  }
}
