// The service page (administrators): how the service runs, its last log
// lines, and stopping or restarting it. While it restarts or stops the page
// keeps asking until the service answers again with another start time, or
// no longer answers.

import { ApiError } from './api';
import type { MessageKey, Params } from './i18n';
import { pad } from './format';

type Translate = (key: MessageKey, params?: Params) => string;

/** How long the service has been running, e.g. `1:02:03`, with whole days
 * apart (`3 d 1:02:03`). */
export function formatUptime(seconds: number, t: Translate): string {
  const whole = Math.max(0, Math.floor(seconds));
  const days = Math.floor(whole / 86_400);
  const rest = whole % 86_400;
  const time = `${Math.floor(rest / 3_600)}:${pad(Math.floor(rest / 60) % 60)}:${pad(rest % 60)}`;
  return days > 0 ? t('service.uptime_days', { days, time }) : time;
}

/** Where the page stands with the service. */
export type Phase =
  | { kind: 'running' }
  /** It stopped answering on its own. */
  | { kind: 'unreachable' }
  /** Asked to restart: waits for an answer with another start time than
   * `startedAt`, since `since` (ms). */
  | { kind: 'restarting'; startedAt: string; since: number }
  | { kind: 'stopping' }
  /** Stopped: it cannot be started from the browser. */
  | { kind: 'stopped' }
  /** Running again after a restart or a stop. */
  | { kind: 'back' };

export type PhaseEvent =
  | { type: 'restart'; startedAt: string; at: number }
  | { type: 'stop' }
  /** The service answered, started at `startedAt`. */
  | { type: 'answered'; startedAt: string }
  | { type: 'unreachable' };

/** The phase after `event`. */
export function nextPhase(phase: Phase, event: PhaseEvent): Phase {
  const changing = phase.kind === 'restarting' || phase.kind === 'stopping';
  switch (event.type) {
    case 'restart':
      if (changing || phase.kind === 'stopped') return phase;
      return { kind: 'restarting', startedAt: event.startedAt, since: event.at };
    case 'stop':
      if (changing || phase.kind === 'stopped') return phase;
      return { kind: 'stopping' };
    case 'answered':
      if (phase.kind === 'restarting')
        return event.startedAt === phase.startedAt ? phase : { kind: 'back' };
      if (phase.kind === 'stopping') return phase;
      if (phase.kind === 'stopped' || phase.kind === 'back') return { kind: 'back' };
      return { kind: 'running' };
    case 'unreachable':
      if (phase.kind === 'restarting' || phase.kind === 'stopped') return phase;
      if (phase.kind === 'stopping') return { kind: 'stopped' };
      return { kind: 'unreachable' };
  }
}

/** The event a failed request means: unreachable if the network failed;
 * `null` for a refusal, which the page shows as an error. */
export function phaseEvent(error: unknown): PhaseEvent | null {
  if (error instanceof ApiError) return error.code === 'network' ? { type: 'unreachable' } : null;
  return error instanceof TypeError ? { type: 'unreachable' } : null;
}

/** How often the page asks the service in `phase`, in ms. */
export function pollInterval(phase: Phase): number {
  switch (phase.kind) {
    case 'restarting':
    case 'stopping':
      return 1_000;
    case 'stopped':
      return 5_000;
    default:
      return 2_000;
  }
}

/** How long a restart may take before the page says it is overdue. */
export const RESTART_PATIENCE_MS = 60_000;

/** Whether a restart has taken longer than it should by `now` (ms). */
export function restartOverdue(phase: Phase, now: number): boolean {
  return phase.kind === 'restarting' && now - phase.since >= RESTART_PATIENCE_MS;
}

/** The question before a restart or stop; stronger while a run is under
 * way or the start lights count down. */
export function confirmText(action: 'restart' | 'stop', busy: boolean, t: Translate): string {
  const question = t(action === 'restart' ? 'service.confirm_restart' : 'service.confirm_stop');
  return busy ? `${question} ${t('service.confirm_busy')}` : question;
}
