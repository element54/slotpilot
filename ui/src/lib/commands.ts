import type { MessageKey } from './i18n'
import type { RaceCommand, RaceStatus, SessionKind } from './protocol'

/** The commands race control can give, in button order. Qualifying and a
 * race in heats (`heats`) add ending a run or heat early, and between runs
 * or heats `start` begins the next one; a heat can also be discarded and
 * driven again. While the start lights count down (`countingDown`), a
 * pause calls the start or resume off. */
export function commandsFor(
  kind: SessionKind,
  state: RaceStatus,
  heats = false,
  countingDown = false,
): RaceCommand[] {
  if (countingDown) {
    if (state === 'setup') return ['pause']
    return commandsFor(kind, state, heats).map((command) =>
      command === 'start' || command === 'resume' ? 'pause' : command,
    )
  }
  const early: RaceCommand[] =
    kind === 'qualifying' ? ['end_run'] : heats && kind === 'race' ? ['end_run', 'discard_heat'] : []
  switch (state) {
    case 'setup':
      return ['start']
    case 'running':
      return ['pause', ...early, 'end', 'restart', 'discard']
    case 'paused':
      return ['resume', ...early, 'end', 'restart', 'discard']
    case 'between_runs':
      return ['start', 'end', 'restart', 'discard']
    case 'over':
      return ['back_to_setup', 'restart', 'discard']
  }
}

/** The text of a command's button; `heats` in a race in heats. */
export function commandLabel(
  command: RaceCommand,
  state: RaceStatus,
  heats: boolean,
  countingDown = false,
): MessageKey {
  if (command === 'pause' && countingDown) return 'action.cancel_start'
  if (command === 'start' && state === 'between_runs') {
    return heats ? 'action.next_heat' : 'action.next_run'
  }
  if (command === 'end_run' && heats) return 'action.end_heat'
  return `action.${command}`
}

/** Whether a command needs the controller connected: the service refuses
 * to start or resume without it (e.g. while it reconnects or a connector
 * test has the port), while pausing, ending and discarding always work. */
export function needsController(command: RaceCommand): boolean {
  return command === 'start' || command === 'resume'
}
