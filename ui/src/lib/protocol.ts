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

export interface Snapshot {
  type: 'snapshot'
  state: RaceStatus
  mode: Mode
  lanes: number
  elapsed_ms: number
  standings: Standing[]
}

export type ErrorCode = 'bad_message' | 'not_allowed' | 'unknown_lane'

export interface ErrorMessage {
  type: 'error'
  code: ErrorCode
}

export type ServerMessage = Snapshot | ErrorMessage

export type ClientMessage =
  | { type: 'start' | 'pause' | 'resume' | 'end' | 'discard' | 'restart' }
  | { type: 'sim_pass'; lane: number }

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
