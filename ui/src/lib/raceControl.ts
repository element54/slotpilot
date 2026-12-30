// Race control's commands as the buttons and shortcuts give them, the same
// on the race page and over the race views.

import { chaosSwitchNotice, commandBlockedBy, commandLabel, commandsFor } from './commands';
import { askMetreLaps, confirmDialog } from './confirm';
import { missingDevicesNotices, updatingNotice } from './deviceStatus';
import { leftOutNotice } from './field';
import type { MessageKey, Translate } from './i18n';
import { laneLabel, laneName } from './lanes';
import { turnsOf, type Turns } from './meeting';
import type { ClientMessage, DeviceStatus, RaceCommand, Snapshot } from './protocol';
import { holdingStart } from './ready';
import { isCountingDown } from './startLights';

/** Whether the race is, or will be, driven in heats. */
export function inHeats(snapshot: Pick<Snapshot, 'kind' | 'meeting'>): boolean {
  return snapshot.kind === 'race' && snapshot.meeting !== null;
}

/** The commands race control can give now, in button order. */
export function offeredCommands(
  snapshot: Pick<Snapshot, 'kind' | 'state' | 'meeting' | 'qualifying' | 'start_lights'>,
): RaceCommand[] {
  return commandsFor(
    snapshot.kind,
    snapshot.state,
    turnsOf(snapshot),
    isCountingDown(snapshot.start_lights ?? null),
  );
}

/** The weather race control can call now: rain, or dry weather (`false`)
 * while it rains or rain is coming; `null` outside practice and races with
 * rain, and while nothing runs or is paused. Calling what the weather is
 * now calls off a change coming. */
export function weatherCall(
  snapshot: Pick<Snapshot, 'kind' | 'state' | 'weather'>,
): { rain: boolean } | null {
  const weather = snapshot.weather;
  if (!weather || snapshot.kind === 'qualifying') return null;
  if (snapshot.state !== 'running' && snapshot.state !== 'paused') return null;
  const coming = weather.coming?.rain ?? weather.rain;
  return { rain: !coming };
}

/** Why `command` is held back now (a firmware update, devices not
 * connected, chaos switches on, drivers without a lane), as race control's
 * notices say; `null` when it is not. */
export function blockedBy(
  command: RaceCommand,
  snapshot: Pick<Snapshot, 'kind' | 'state' | 'track' | 'chaos_switches' | 'drivers_without_lane'>,
  devices: readonly DeviceStatus[],
  t: Translate,
): string | null {
  const lane = (index: number) => laneLabel(snapshot.track.lanes, index, t);
  return commandBlockedBy(command, [
    updatingNotice(devices, t),
    missingDevicesNotices(devices, t, snapshot.state === 'running').blocking,
    chaosSwitchNotice(snapshot.chaos_switches ?? [], lane, t),
    leftOutNotice(snapshot, t),
  ]);
}

/** Whether `command` is held back now (`blockedBy`). */
export function isHeldBack(
  command: RaceCommand,
  snapshot: Pick<Snapshot, 'kind' | 'state' | 'track' | 'chaos_switches' | 'drivers_without_lane'>,
  devices: readonly DeviceStatus[],
): boolean {
  return blockedBy(command, snapshot, devices, (key) => key) !== null;
}

/** What is asked before commands that lose the current standings or close
 * the race. */
const confirmations: Partial<Record<RaceCommand, MessageKey>> = {
  end: 'confirm.end',
  discard: 'confirm.discard',
  restart: 'confirm.restart',
};

/** What is asked before a heat, group or single run is dropped. */
const discarding: Record<NonNullable<Turns>, MessageKey> = {
  heats: 'confirm.discard_heat',
  groups: 'confirm.discard_group',
  drivers: 'confirm.discard_run',
};

/** What is asked before `command`, with what is lost below it (`detail`)
 * and the text of the button that gives it; `null` where nothing is.
 * Ending while the metre laps wait for their entry leaves them out, which
 * the plain question would not tell; before that, and in a race in heats,
 * `giveCommand` asks for those the snapshot names as missing instead. */
export function commandQuestion(
  command: RaceCommand,
  snapshot: Pick<Snapshot, 'kind' | 'state' | 'meeting' | 'qualifying'>,
  t: Translate,
): { text: string; confirm: string; detail?: string } | null {
  if (command === 'end' && snapshot.state === 'metre_laps' && !inHeats(snapshot)) {
    return {
      text: t('confirm.end_metre_laps'),
      detail: t('confirm.end_metre_laps_detail'),
      confirm: t('action.end_without_metre_laps'),
    };
  }
  const turns = turnsOf(snapshot);
  const question =
    command === 'discard_heat' ? discarding[turns ?? 'heats'] : confirmations[command];
  if (question === undefined) return null;
  return {
    text: t(question, { kind: t(`kind.noun.${snapshot.kind}`) }),
    confirm: t(commandLabel(command, snapshot.state, turns)),
  };
}

/** The message of `command`. A start carries no name: the service names
 * the run it begins with the name of the next run, which is part of the
 * shared setup (`name_next_run`), so the race page and the buttons over a
 * race view start alike. */
export function commandMessage(command: RaceCommand): ClientMessage {
  return { type: command };
}

/** What is asked before a start while the race profile waits for lanes
 * that are not ready (named by the lanes' names); `null` when nothing
 * holds it back. */
export function notReadyQuestion(
  snapshot: Pick<Snapshot, 'ready' | 'track'>,
  t: Translate,
): string | null {
  const waiting = holdingStart(snapshot);
  if (waiting.length === 0) return null;
  const lanes = waiting.map((index) => laneName(snapshot.track.lanes, index, t)).join(', ');
  return t('confirm.start_not_ready', { lanes, count: waiting.length });
}

/** Whether an early end asks for the metre laps still missing. In a race of
 * one run whose time is up it does not: their fields are open already. */
function asksMetreLaps(
  snapshot: Pick<Snapshot, 'state' | 'meeting' | 'open_metre_lap_lanes'>,
): boolean {
  if (snapshot.meeting) return (snapshot.meeting.open_metre_laps ?? []).length > 0;
  return snapshot.state !== 'metre_laps' && (snapshot.open_metre_lap_lanes ?? []).length > 0;
}

/** Gives `command`, after asking where it cannot be undone, and before a
 * start that not everyone is ready for (which then starts anyway). A race
 * ending with the metre lap ends with those still missing, asked for
 * instead of the plain question. Whether it was given. */
export async function giveCommand(
  command: RaceCommand,
  snapshot: Pick<
    Snapshot,
    'kind' | 'state' | 'meeting' | 'qualifying' | 'ready' | 'track' | 'open_metre_lap_lanes'
  >,
  send: (message: ClientMessage) => void,
  t: Translate,
): Promise<boolean> {
  if (command === 'end' && asksMetreLaps(snapshot)) {
    const metreLaps = await askMetreLaps(t, snapshot);
    if (metreLaps === null) return false;
    send({ type: 'end', metre_laps: metreLaps });
    return true;
  }
  const question = commandQuestion(command, snapshot, t);
  if (question && !(await confirmDialog(t, question.text, { ...question, danger: true })))
    return false;
  const notReady = command === 'start' ? notReadyQuestion(snapshot, t) : null;
  if (notReady !== null) {
    if (!(await confirmDialog(t, notReady, { confirm: t('action.start_anyway') }))) return false;
    send({ type: 'start', anyway: true });
    return true;
  }
  send(commandMessage(command));
  return true;
}

/** What race control is told of lanes whose start/finish sensor bounces
 * (track lanes counting from 0, as the snapshot's `sensor_bounce`). */
export function sensorBounceNotices(lanes: readonly number[], t: Translate): string[] {
  return lanes.map((index) => t('sensor_bounce.notice', { lane: index + 1 }));
}
