import type { MessageKey, Params } from './i18n';
import { stateText, type Turns } from './meeting';
import type { RaceCommand, RaceStatus, SessionKind } from './protocol';

/** The commands race control can give, in button order. Qualifying and a
 * race in heats add ending a run or heat early, and between runs or heats
 * `start` begins the next one; where drivers take turns (`turns`), the
 * heat, group or driver under way can also be discarded and driven again. While the start lights count down (`countingDown`), a
 * pause calls the start or resume off. */
export function commandsFor(
  kind: SessionKind,
  state: RaceStatus,
  turns: Turns = null,
  countingDown = false,
): RaceCommand[] {
  if (countingDown) {
    if (state === 'setup') return ['pause'];
    return commandsFor(kind, state, turns).map((command) =>
      command === 'start' || command === 'resume' ? 'pause' : command,
    );
  }
  const early: RaceCommand[] = turns
    ? ['end_run', 'discard_heat']
    : kind === 'qualifying'
      ? ['end_run']
      : [];
  switch (state) {
    case 'setup':
      return ['start'];
    case 'running':
      return ['pause', ...early, 'end', 'restart', 'discard'];
    case 'paused':
      return ['resume', ...early, 'end', 'restart', 'discard'];
    case 'between_runs':
      return ['start', 'end', 'restart', 'discard'];
    // The metre laps are entered apart; ending leaves them out.
    case 'metre_laps':
      return [...(turns ? (['discard_heat'] as const) : []), 'end', 'restart', 'discard'];
    case 'over':
      return ['back_to_setup', 'restart', 'discard'];
  }
}

/** The text of a command's button, by what drives in turn. */
export function commandLabel(
  command: RaceCommand,
  state: RaceStatus,
  turns: Turns,
  countingDown = false,
): MessageKey {
  if (command === 'pause' && countingDown) return 'action.cancel_start';
  if (command === 'start' && state === 'between_runs') {
    if (turns === 'groups') return 'action.next_group';
    return turns === 'heats' ? 'action.next_heat' : 'action.next_run';
  }
  if (turns === 'groups' && (command === 'end_run' || command === 'discard_heat')) {
    return command === 'end_run' ? 'action.end_group' : 'action.discard_group';
  }
  if (command === 'discard_heat' && turns === 'drivers') return 'action.discard_run';
  if (command === 'end_run' && turns === 'heats') return 'action.end_heat';
  return `action.${command}`;
}

/** Whether a command needs the devices connected: the service refuses to
 * start or resume without the main device and those that pause on
 * failure (e.g. while one reconnects or a connector test has the port),
 * while pausing, ending and discarding always work. */
export function needsController(command: RaceCommand): boolean {
  return command === 'start' || command === 'resume';
}

/** Why race control cannot give a command now: the first of the notices
 * that hold starting and resuming back (devices not connected, chaos
 * switches on), as the button's tooltip; `null` when it can. */
export function commandBlockedBy(
  command: RaceCommand,
  notices: readonly (string | null)[],
): string | null {
  if (!needsController(command)) return null;
  return notices.find((notice) => notice !== null) ?? null;
}

/** The badge of the run's state in race control's header: its text and
 * look. In setup and between runs, `devicesBlocking` (devices keep the
 * start back) says not connected rather than ready, or, while one is
 * `updating` its firmware, that. */
export function stateBadge(
  state: RaceStatus,
  devicesBlocking: boolean,
  updating = false,
  turns: Turns = null,
): { key: MessageKey; look: 'running' | 'paused' | null } {
  if (devicesBlocking && (state === 'setup' || state === 'between_runs')) {
    return { key: updating ? 'devices.state.updating' : 'devices.state.off', look: 'paused' };
  }
  const look = state === 'running' || state === 'paused' ? state : null;
  return { key: stateText(state, turns), look };
}

/** What race control's notice says while chaos switches are on (`lane`
 * names a lane counted from 0; `null` in `switches` is one without a
 * lane); `null` while none is. Starting and resuming wait for them. */
export function chaosSwitchNotice(
  switches: readonly (number | null)[],
  lane: (index: number) => string,
  t: (key: MessageKey, params?: Params) => string,
): string | null {
  if (switches.length === 0) return null;
  const names = switches.map((index) => (index === null ? t('chaos_switch.general') : lane(index)));
  // A lane may have a switch of its own and one it shares.
  return t('chaos_switch.on', { names: [...new Set(names)].join(', ') });
}
