import { describe, expect, it } from 'vitest';
import type { Params } from './i18n';
import { ApiError } from './api';
import {
  RESTART_PATIENCE_MS,
  confirmText,
  formatUptime,
  nextPhase,
  phaseEvent,
  pollInterval,
  restartOverdue,
  type Phase,
} from './servicePage';

const t = (key: string, params?: Params) => (params ? `${key} ${JSON.stringify(params)}` : key);

describe('formatUptime', () => {
  it('shows hours, minutes and seconds', () => {
    expect(formatUptime(0, t)).toBe('0:00:00');
    expect(formatUptime(59, t)).toBe('0:00:59');
    expect(formatUptime(3_723, t)).toBe('1:02:03');
    expect(formatUptime(86_399, t)).toBe('23:59:59');
  });

  it('counts whole days apart', () => {
    expect(formatUptime(86_400, t)).toBe('service.uptime_days {"days":1,"time":"0:00:00"}');
    expect(formatUptime(3 * 86_400 + 3_723, t)).toBe(
      'service.uptime_days {"days":3,"time":"1:02:03"}',
    );
  });
});

describe('the phases of the page', () => {
  const running: Phase = { kind: 'running' };

  it('waits for a restarted service to answer with another start', () => {
    let phase = nextPhase(running, { type: 'restart', startedAt: 'A', at: 1_000 });
    expect(phase).toEqual({ kind: 'restarting', startedAt: 'A', since: 1_000 });
    // Still the old one, or not reachable meanwhile: still restarting.
    phase = nextPhase(phase, { type: 'answered', startedAt: 'A' });
    expect(phase.kind).toBe('restarting');
    phase = nextPhase(phase, { type: 'unreachable' });
    expect(phase.kind).toBe('restarting');
    phase = nextPhase(phase, { type: 'answered', startedAt: 'B' });
    expect(phase).toEqual({ kind: 'back' });
  });

  it('is stopped once the service no longer answers after a stop', () => {
    let phase = nextPhase(running, { type: 'stop' });
    expect(phase).toEqual({ kind: 'stopping' });
    phase = nextPhase(phase, { type: 'answered', startedAt: 'A' });
    expect(phase).toEqual({ kind: 'stopping' });
    phase = nextPhase(phase, { type: 'unreachable' });
    expect(phase).toEqual({ kind: 'stopped' });
    // Started again by someone on the machine.
    phase = nextPhase(phase, { type: 'answered', startedAt: 'B' });
    expect(phase).toEqual({ kind: 'back' });
  });

  it('notices a service gone away and back on its own', () => {
    let phase = nextPhase(running, { type: 'unreachable' });
    expect(phase).toEqual({ kind: 'unreachable' });
    phase = nextPhase(phase, { type: 'answered', startedAt: 'A' });
    expect(phase).toEqual({ kind: 'running' });
    expect(nextPhase({ kind: 'back' }, { type: 'answered', startedAt: 'B' })).toEqual({
      kind: 'back',
    });
  });

  it('takes no second stop or restart while one is under way', () => {
    const restarting: Phase = { kind: 'restarting', startedAt: 'A', since: 0 };
    expect(nextPhase(restarting, { type: 'stop' })).toBe(restarting);
    expect(nextPhase({ kind: 'stopped' }, { type: 'restart', startedAt: 'A', at: 0 })).toEqual({
      kind: 'stopped',
    });
  });

  it('asks more often while the service changes', () => {
    expect(pollInterval({ kind: 'running' })).toBe(2_000);
    expect(pollInterval({ kind: 'restarting', startedAt: 'A', since: 0 })).toBe(1_000);
    expect(pollInterval({ kind: 'stopping' })).toBe(1_000);
    expect(pollInterval({ kind: 'stopped' })).toBe(5_000);
  });

  it('says when a restart takes too long', () => {
    const phase: Phase = { kind: 'restarting', startedAt: 'A', since: 1_000 };
    expect(restartOverdue(phase, 1_000 + RESTART_PATIENCE_MS - 1)).toBe(false);
    expect(restartOverdue(phase, 1_000 + RESTART_PATIENCE_MS)).toBe(true);
    expect(restartOverdue({ kind: 'running' }, 1e12)).toBe(false);
  });

  it('reads a failed request as unreachable only if the network failed', () => {
    expect(phaseEvent(new ApiError('network'))).toEqual({ type: 'unreachable' });
    expect(phaseEvent(new TypeError('Failed to fetch'))).toEqual({ type: 'unreachable' });
    expect(phaseEvent(new ApiError('unauthorized'))).toBeNull();
  });
});

describe('confirmText', () => {
  it('warns more strongly while a run is under way', () => {
    expect(confirmText('restart', false, t)).toBe('service.confirm_restart');
    expect(confirmText('restart', true, t)).toBe('service.confirm_restart service.confirm_busy');
    expect(confirmText('stop', false, t)).toBe('service.confirm_stop');
    expect(confirmText('stop', true, t)).toBe('service.confirm_stop service.confirm_busy');
  });
});
