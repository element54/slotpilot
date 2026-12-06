// Which page a link opens. A race view is a set of plain URL parameters,
// e.g. `?view=tv&lanes=1,3&theme=dark&lang=de`, so that a saved preset can
// later be the same set of parameters.

import { languages, type Language } from '../i18n'
import type { Theme } from '../theme'

/** The designs a race view can show. */
export const designs = ['tv', 'tower'] as const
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
}

/** View settings while they are being chosen: the design may be missing. */
export type ViewDraft = Omit<ViewSettings, 'design'> & { design: Design | null }

export type Route =
  | { page: 'control' }
  | { page: 'view'; settings: ViewSettings }
  | { page: 'chooser'; settings: ViewDraft }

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

/** The page that the query string `search` of a link opens. */
export function parseRoute(search: string): Route {
  const params = new URLSearchParams(search)
  if (!params.has('view')) return { page: 'control' }
  const design = params.get('view')
  const theme = params.get('theme')
  const language = params.get('lang')
  const rest = {
    lanes: parseLanes(params.get('lanes')),
    theme: isTheme(theme) ? theme : null,
    language: isLanguage(language) ? language : null,
  }
  return isDesign(design)
    ? { page: 'view', settings: { design, ...rest } }
    : { page: 'chooser', settings: { design: null, ...rest } }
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

/** The query string of the link that opens a view. */
export function viewSearch(settings: ViewSettings): string {
  const parts = [`view=${settings.design}`]
  if (settings.lanes !== null && settings.lanes.length > 0) {
    parts.push(`lanes=${formatLanes(settings.lanes)}`)
  }
  if (settings.theme !== null) parts.push(`theme=${settings.theme}`)
  if (settings.language !== null) parts.push(`lang=${settings.language}`)
  return `?${parts.join('&')}`
}
