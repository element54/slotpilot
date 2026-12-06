import type { RaceCommand, RaceStatus, SessionKind } from './protocol'

/** The commands race control can give, in button order. Qualifying adds
 * ending a run early, and between runs `start` begins the next run. */
export function commandsFor(kind: SessionKind, state: RaceStatus): RaceCommand[] {
  const endRun: RaceCommand[] = kind === 'qualifying' ? ['end_run'] : []
  switch (state) {
    case 'setup':
      return ['start']
    case 'running':
      return ['pause', ...endRun, 'end', 'restart', 'discard']
    case 'paused':
      return ['resume', ...endRun, 'end', 'restart', 'discard']
    case 'between_runs':
      return ['start', 'end', 'restart', 'discard']
    case 'over':
      return ['restart', 'discard']
  }
}
