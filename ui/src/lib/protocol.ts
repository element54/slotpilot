// The messages exchanged with the SlotPilot service over the WebSocket
// `/ws`. Their types come from the service's OpenAPI specification
// (`api-types.ts`, made by `pnpm gen:api` from schemas/openapi.json, where
// the messages are components); the names here are aliases of them, kept
// for the rest of the UI.

import type { components } from './api-types';

/** The components of the service's OpenAPI specification. */
type Schemas = components['schemas'];

/** A message of the service, told apart by `type`. */
export type ServerMessage = Schemas['ServerMessage'];

/** The race as it stands: sent after every change and ten times a second
 * while a run is live. */
export type Snapshot = Schemas['Snapshot'];

/** What changes rarely (speech settings, the controller, a run to
 * recover, the mini race, penalty rules, profile lists): sent on
 * connecting before the first snapshot, whenever it changes, and again
 * after messages the connection missed. */
export type Status = Schemas['Status'];

export type RaceStatus = Schemas['RaceStatus'];

/** What runs: practice, qualifying, a race, or a mini race (a race set up
 * without a race profile). */
export type SessionKind = Schemas['SessionKind'];

/** Whether `kind` is a race: one with a race profile or a mini race. */
export function isRace(kind: SessionKind): boolean {
  return kind === 'race' || kind === 'mini';
}

/** Whether a run of this kind has tanks if its race profile uses fuel:
 * races and practice, not qualifying. */
export function usesFuel(kind: SessionKind): boolean {
  return kind !== 'qualifying';
}

/** How a mini race lasts. */
export type MiniLength = Schemas['MiniLength'];

/** A race set up without a race profile. The service sends every field;
 * it takes `fuel_per_lap` missing as no fuel, `start_lights` as off. */
export type MiniRace = Schemas['MiniRace'];

/** How long a run lasts, as race control may set it in setup: laps or a
 * duration in seconds. */
export type RunLength = Schemas['RunLength'];

/** The length of the chosen kind in setup: the race profile's own and
 * what race control set in place of it. */
export type SetupLength = Schemas['SetupLength'];

export type Mode = Schemas['Mode'];
export type Gap = Schemas['Gap'];
export type Standing = Schemas['Standing'];
/** How evenly a driver laps in a consistency race. */
export type LiveConsistency = Schemas['LiveConsistency'];
export type KnockedOut = Schemas['KnockedOut'];
/** The start gap a lane would get in the pursuit race about to start. */
export type PursuitGap = Schemas['PursuitGap'];
export type KnockoutState = Schemas['Knockout'];
export type ChangeRule = Schemas['ChangeRule'];
export type NextChange = Schemas['NextChange'];
export type StopAndGo = Schemas['StopAndGo'];
export type Penalty = Schemas['Penalty'];
export type PenaltyStatus = Schemas['PenaltyStatus'];
export type PenaltySource = Schemas['PenaltySource'];
export type PenaltyEntry = Schemas['PenaltyEntry'];
export type Correction = Schemas['Correction'];
export type CorrectionEntry = Schemas['CorrectionEntry'];
export type PenaltyRules = Schemas['PenaltyRules'];
export type Fuel = Schemas['Fuel'];
/** A car's tires, in a run with tire wear. */
export type Tires = Schemas['Tires'];
/** Fuel or tire wear by driving style: the last lap and the laps left. */
export type Consumption = Schemas['Consumption'];
export type Thirst = Schemas['Thirst'];
/** The race profile's tire rules, as the race views need them. */
export type TireRules = Schemas['TireRules'];
/** The weather of the run under way, in a run with rain. */
export type Weather = Schemas['Weather'];
/** Who is asked to be ready before the next start, and who is. */
export type Ready = Schemas['Ready'];
export type DriverRef = Schemas['DriverRef'];
export type TeamRef = Schemas['TeamRef'];
export type CarRef = Schemas['CarRef'];
export type Lane = Schemas['Lane'];
export type Refuel = Schemas['Refuel'];
export type ProfileRef = Schemas['ProfileRef'];
/** What the displays speak, as administrators set it. */
export type SpeechSettings = Schemas['Speech'];
/** One of those who may speak the announcements, in the order of the
 * speech table. */
export type SpeechEntry = Schemas['SpeechEntryNotice'];
export type Podium = Schemas['Podium'];
export type PodiumEntry = Schemas['PodiumEntry'];
export type RecordBeaten = Schemas['RecordBeaten'];
/** A device of the chosen track profile and how the connection to it
 * stands. */
export type DeviceStatus = Schemas['DeviceDto'];
export type DeviceState = Schemas['DeviceState'];
export type ControllerError = Schemas['ControllerError'];
export type StartLights = Schemas['StartLights'];
export type Recovery = Schemas['Recovery'];
export type Rotation = Schemas['Rotation'];
export type Seeding = Schemas['Seeding'];
export type MeetingFormat = Schemas['MeetingFormat'];
export type StartOrder = Schemas['StartOrder'];
export type Entrant = Schemas['Entrant'];
/** One of the field, with the lane they have. */
export type FieldEntry = Schemas['FieldEntry'];
export type Round = Schemas['Round'];
export type Heat = Schemas['Heat'];
export type DriverMetreLap = Schemas['DriverMetreLap'];
export type MeetingStanding = Schemas['MeetingStanding'];
export type Meeting = Schemas['Meeting'];
export type QualifyingPlan = Schemas['QualifyingPlan'];
export type Practice = Schemas['Practice'];
export type PracticeStanding = Schemas['PracticeStanding'];
/** An event worth announcing; lanes count from 0, times in ms. */
export type Announcement = Schemas['Announcement'];
/** Why a start button at the track started or resumed nothing. */
export type StartRefusal = Schemas['StartRefusal'];
/** A saved run played back on the race views: on every display (race
 * control's) or on this one alone; its `snapshot` is shown in place of the
 * race. */
export type Replay = Schemas['Replay'];
export type ReplayScope = Schemas['ReplayScope'];

/** Why the service refused a command of this connection. */
export type ErrorCode = Schemas['WsErrorCode'];

/** A command to the service, as `POST /api/commands` also takes it. */
export type ClientMessage = Schemas['Command'];

/** A driver and their car, by id. */
export type EntrantInput = Schemas['EntrantInput'];

/** The commands race control gives with a button or key of its own. */
export type RaceCommand = Extract<
  ClientMessage['type'],
  | 'start'
  | 'pause'
  | 'resume'
  | 'end'
  | 'end_run'
  | 'discard_heat'
  | 'back_to_setup'
  | 'discard'
  | 'restart'
>;

const serverMessageTypes: Record<ServerMessage['type'], true> = {
  snapshot: true,
  status: true,
  announcements: true,
  replay: true,
  error: true,
  probe: true,
  heartbeat: true,
};

/** Reads a message from the service; `null` if it is not one. */
export function parseServerMessage(text: string): ServerMessage | null {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof value !== 'object' || value === null) return null;
  const type = (value as { type?: unknown }).type;
  return typeof type === 'string' && Object.hasOwn(serverMessageTypes, type)
    ? (value as ServerMessage)
    : null;
}
