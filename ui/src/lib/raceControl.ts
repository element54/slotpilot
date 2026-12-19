// Race control's commands as the buttons and shortcuts give them, the same
// on the race page and over the race views.

import { chaosSwitchNotice, commandBlockedBy, commandsFor } from './commands';
import { confirmDialog } from './confirm';
import { missingDevicesNotices } from './deviceStatus';
import type { MessageKey, Translate } from './i18n';
import { laneLabel } from './lanes';
import type { ClientMessage, DeviceStatus, RaceCommand, Snapshot } from './protocol';
import { isCountingDown } from './startLights';

/** Whether the race is, or will be, driven in heats. */
export function inHeats(snapshot: Pick<Snapshot, 'kind' | 'meeting'>): boolean {
  return snapshot.kind === 'race' && snapshot.meeting !== null;
}

/** The commands race control can give now, in button order. */
export function offeredCommands(
  snapshot: Pick<Snapshot, 'kind' | 'state' | 'meeting' | 'start_lights'>,
): RaceCommand[] {
  return commandsFor(
    snapshot.kind,
    snapshot.state,
    inHeats(snapshot),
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

/** Why `command` is held back now (devices not connected, chaos switches
 * on), as race control's notices say; `null` when it is not. */
export function blockedBy(
  command: RaceCommand,
  snapshot: Pick<Snapshot, 'state' | 'track' | 'chaos_switches'>,
  devices: readonly DeviceStatus[],
  t: Translate,
): string | null {
  const lane = (index: number) => laneLabel(snapshot.track.lanes, index, t);
  return commandBlockedBy(command, [
    missingDevicesNotices(devices, t, snapshot.state === 'running').blocking,
    chaosSwitchNotice(snapshot.chaos_switches ?? [], lane, t),
  ]);
}

/** Whether `command` is held back now (`blockedBy`). */
export function isHeldBack(
  command: RaceCommand,
  snapshot: Pick<Snapshot, 'state' | 'track' | 'chaos_switches'>,
  devices: readonly DeviceStatus[],
): boolean {
  return blockedBy(command, snapshot, devices, (key) => key) !== null;
}

/** What is asked before commands that lose the current standings or close
 * the race. */
const confirmations: Partial<Record<RaceCommand, MessageKey>> = {
  end: 'confirm.end',
  discard: 'confirm.discard',
  discard_heat: 'confirm.discard_heat',
  restart: 'confirm.restart',
};

/** The message of `command`; a start carries the name race control gave
 * the run (`name`, trimmed), if any. The service takes it only where a
 * new run begins, not for the next run or heat. */
export function commandMessage(command: RaceCommand, name = ''): ClientMessage {
  const trimmed = name.trim();
  return command === 'start' && trimmed !== ''
    ? { type: 'start', name: trimmed }
    : { type: command };
}

/** The name for the next start after `command` was given: kept, so a
 * restart (or a start called off, or a run discarded) is named again;
 * emptied once race control sets up the next run. */
export function nameAfter(command: RaceCommand, name: string): string {
  return command === 'back_to_setup' ? '' : name;
}

/** Gives `command`, after asking where it cannot be undone; a start with
 * the run's `name`. Whether it was given. */
export async function giveCommand(
  command: RaceCommand,
  kind: Snapshot['kind'],
  send: (message: ClientMessage) => void,
  t: Translate,
  name = '',
): Promise<boolean> {
  const question = confirmations[command];
  if (
    question &&
    !(await confirmDialog(t, t(question, { kind: t(`kind.noun.${kind}`) }), {
      confirm: t(`action.${command}` as MessageKey),
      danger: true,
    }))
  )
    return false;
  send(commandMessage(command, name));
  return true;
}

/** What race control is told of lanes whose start/finish sensor bounces
 * (track lanes counting from 0, as the snapshot's `sensor_bounce`). */
export function sensorBounceNotices(lanes: readonly number[], t: Translate): string[] {
  return lanes.map((index) => t('sensor_bounce.notice', { lane: index + 1 }));
}
