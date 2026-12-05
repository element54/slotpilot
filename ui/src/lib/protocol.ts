// Messages from the SlotPilot service, mirroring
// crates/slotpilot-server/src/protocol.rs.

export type RaceStatus = 'setup' | 'running' | 'paused' | 'over'

export type Mode = { kind: 'laps'; laps: number } | { kind: 'time'; duration_ms: number }

export type Gap = { kind: 'laps'; laps: number } | { kind: 'time'; ms: number }

export interface Standing {
  lane: number
  laps: number
  last_lap_ms: number | null
  best_lap_ms: number | null
  finished: boolean
  gap: Gap | null
}

export interface DriverRef {
  id: number
  name: string
  /** Three characters, for narrow views. */
  short_name: string
  /** Where the photo is served; `null` without one. */
  photo: string | null
}

export interface CarRef {
  id: number
  name: string
}

export interface Lane {
  /** `null`: show the lane number in the UI language. */
  name: string | null
  /** `#rrggbb` */
  color: string
  /** Who drives on this lane, if race control has assigned someone. */
  driver: DriverRef | null
  car: CarRef | null
}

export interface ProfileRef {
  id: string
  name: string
}

export interface Snapshot {
  type: 'snapshot'
  state: RaceStatus
  /** The track profile of the race, or chosen for the next one. */
  track: ProfileRef & { lanes: Lane[] }
  /** The race profile of the race, or chosen for the next one. */
  race_profile: ProfileRef
  mode: Mode
  elapsed_ms: number
  standings: Standing[]
  /** The profiles to choose from before the start. */
  profiles: { tracks: ProfileRef[]; races: ProfileRef[] }
}

export type ErrorCode =
  | 'bad_message'
  | 'not_allowed'
  | 'unknown_lane'
  | 'unknown_profile'
  | 'no_profiles'
  | 'unknown_driver'
  | 'unknown_car'
  /** The message needs a login with a suitable role. */
  | 'unauthorized'

export interface ErrorMessage {
  type: 'error'
  code: ErrorCode
}

export type ServerMessage = Snapshot | ErrorMessage

export type RaceCommand = 'start' | 'pause' | 'resume' | 'end' | 'discard' | 'restart'

export type ClientMessage =
  | { type: RaceCommand }
  | { type: 'sim_pass'; lane: number }
  | { type: 'select_track' | 'select_race'; id: string }
  | { type: 'reload_profiles' }
  | { type: 'assign_lane'; lane: number; driver: number | null; car: number | null }

/** Reads a message from the service; `null` if it is not one. */
export function parseServerMessage(text: string): ServerMessage | null {
  let value: unknown
  try {
    value = JSON.parse(text)
  } catch {
    return null
  }
  if (typeof value !== 'object' || value === null) return null
  const type = (value as { type?: unknown }).type
  return type === 'snapshot' || type === 'error' ? (value as ServerMessage) : null
}
