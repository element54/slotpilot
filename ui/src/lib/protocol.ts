// Messages from the SlotPilot service, mirroring
// crates/slotpilot-server/src/protocol.rs.

export type RaceStatus = 'setup' | 'running' | 'paused' | 'between_runs' | 'over'

/** What runs: practice, qualifying or a race. */
export type SessionKind = 'practice' | 'qualifying' | 'race'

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
  /** How announcements say the name; `null`: as written. */
  spoken_name: string | null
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
  /** What runs, or is chosen for the next start. */
  kind: SessionKind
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
  practice: {
    ranking: 'best_lap' | 'laps'
    /** `null`: open-ended. */
    time_limit_ms: number | null
  }
  qualifying: {
    /** How long each participant drives. */
    length: Mode
    /** One at a time: the lane everybody drives on; `null`: all at once. */
    lane: number | null
    /** Lanes whose drivers drive in the current or next run. */
    run: number[]
  }
}

/** An event worth announcing; lanes count from 0, times in ms. */
export type Announcement =
  | {
      kind:
        | 'race_started'
        | 'race_restarted'
        | 'race_paused'
        | 'race_resumed'
        | 'race_discarded'
        | 'time_up'
    }
  | { kind: 'race_over'; winner: number | null }
  | { kind: 'lap_completed'; lane: number; lap: number; time_ms: number }
  | { kind: 'personal_best' | 'fastest_lap'; lane: number; time_ms: number }
  | { kind: 'lead_change' | 'final_lap'; lane: number }
  | { kind: 'finished'; lane: number; position: number }

export interface AnnouncementsMessage {
  type: 'announcements'
  events: Announcement[]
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

export type ServerMessage = Snapshot | AnnouncementsMessage | ErrorMessage

export type RaceCommand =
  | 'start'
  | 'pause'
  | 'resume'
  | 'end'
  | 'end_run'
  | 'discard'
  | 'restart'

export type ClientMessage =
  | { type: RaceCommand }
  | { type: 'sim_pass'; lane: number }
  | { type: 'select_track' | 'select_race'; id: string }
  | { type: 'reload_profiles' }
  | { type: 'select_kind'; kind: SessionKind }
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
  return type === 'snapshot' || type === 'announcements' || type === 'error'
    ? (value as ServerMessage)
    : null
}
