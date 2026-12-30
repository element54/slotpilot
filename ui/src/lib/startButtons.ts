// Start buttons at the track: why one started nothing, in words, and how
// the log of commands names one.

import { commandAction } from './commandLog';
import type { CommandButton, LoggedCommand } from './api';
import type { Translate } from './i18n';
import type { StartRefusal } from './protocol';

/** Every reason a start button may start nothing. */
export const START_REFUSALS = [
  'not_connected',
  'update_running',
  'import_running',
  'chaos_switch_on',
  'no_entrants',
  'drivers_without_lane',
  'recovery_offered',
  'run_over',
  'not_allowed',
  'not_ready',
] as const satisfies readonly StartRefusal[];

// Fails to compile when the protocol gets a reason that is missing above.
type Missing = Exclude<StartRefusal, (typeof START_REFUSALS)[number]>;
const allListed: [Missing] extends [never] ? true : Missing = true;
void allListed;

/** Why a start button started nothing, e.g. "a device is not ready". */
export const refusalText = (reason: StartRefusal, t: Translate): string =>
  t(`start_refused.${reason}`);

/** A start button as the log of commands names it: "Main · input 9", or
 * the device alone for one the simulator played. */
export const buttonText = (button: CommandButton, t: Translate): string =>
  button.input === null
    ? button.device
    : t('command_log.button', { device: button.device, input: button.input });

/** What a logged command did, in words: "Started", or with a start button
 * "Started by button (Main · input 9)" and "Start by button refused: a
 * device is not ready (Main · input 9)", and a start of race control
 * that not everyone was ready for "Started anyway (lanes 1, 3 not
 * ready)". */
export function actionText(command: LoggedCommand, t: Translate): string {
  const action = commandAction(command, t);
  const notReady = command.not_ready ?? [];
  if (notReady.length > 0) {
    return t('command_log.not_ready', {
      action,
      lanes: notReady.join(', '),
      count: notReady.length,
    });
  }
  const button = command.button ?? null;
  if (button === null) return action;
  const where = buttonText(button, t);
  return button.refused === null
    ? t('command_log.action_by_button', { action, button: where })
    : t('command_log.start_refused', { reason: refusalText(button.refused, t), button: where });
}
