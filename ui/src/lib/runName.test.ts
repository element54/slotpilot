import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ClientMessage } from './protocol';
import { RUN_NAME_DELAY_MS, RunNameField, runNameMessage } from './runName.svelte';

describe('the name of the next run', () => {
  it('is sent only when it differs from the shared one, trimmed', () => {
    expect(runNameMessage('  Club race ', null)).toEqual({
      type: 'name_next_run',
      name: 'Club race',
    });
    expect(runNameMessage('Club race ', 'Club race')).toBeNull();
    expect(runNameMessage('  ', null)).toBeNull();
    expect(runNameMessage('', 'Club race')).toEqual({ type: 'name_next_run', name: '' });
  });
});

describe('the field of the name of the next run', () => {
  let sent: ClientMessage[];
  let field: RunNameField;

  beforeEach(() => {
    vi.useFakeTimers();
    sent = [];
    field = new RunNameField((message) => sent.push(message));
  });
  afterEach(() => vi.useRealTimers());

  it('shows the shared name', () => {
    field.follow('Club race');
    expect(field.text).toBe('Club race');
    field.follow(null);
    expect(field.text).toBe('');
  });

  it('sends once typing pauses, not per key', () => {
    field.follow(null);
    field.typed('C');
    field.typed('Cl');
    field.typed('Club');
    vi.advanceTimersByTime(RUN_NAME_DELAY_MS - 1);
    expect(sent).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(sent).toEqual([{ type: 'name_next_run', name: 'Club' }]);
  });

  it('sends at once when committed, e.g. on leaving the field', () => {
    field.follow(null);
    field.typed('Club race');
    field.commit();
    expect(sent).toEqual([{ type: 'name_next_run', name: 'Club race' }]);
    vi.advanceTimersByTime(RUN_NAME_DELAY_MS);
    field.commit();
    expect(sent).toHaveLength(1);
  });

  it('keeps what is being typed when the shared name comes back', () => {
    field.follow(null);
    field.typed('Club ');
    vi.advanceTimersByTime(RUN_NAME_DELAY_MS);
    // The service trims it: the space typed stays.
    field.follow('Club');
    expect(field.text).toBe('Club ');
    field.typed('Club r');
    field.follow('Other');
    expect(field.text).toBe('Club r');
  });

  it('takes a name another browser gave, and its emptying', () => {
    field.follow('Club race');
    field.follow('Final');
    expect(field.text).toBe('Final');
    field.follow(null);
    expect(field.text).toBe('');
    expect(sent).toEqual([]);
  });

  it('is not reset by a snapshot that brings the same name again', () => {
    field.follow('Club');
    field.typed('Club race');
    field.commit();
    // A snapshot of another change, before the service has the new name.
    field.follow('Club');
    expect(field.text).toBe('Club race');
  });

  it('sends a name the service has not confirmed again once connected', () => {
    field.follow('Club');
    field.typed('Final');
    // Sent while reconnecting: the connection drops it.
    field.commit();
    expect(sent).toEqual([{ type: 'name_next_run', name: 'Final' }]);
    // The new connection's first snapshot brings the old name.
    field.follow('Club');
    expect(field.text).toBe('Final');
    field.connected();
    expect(sent).toEqual([
      { type: 'name_next_run', name: 'Final' },
      { type: 'name_next_run', name: 'Final' },
    ]);
    // Once the service has it, nothing is sent again.
    field.follow('Final');
    field.connected();
    expect(sent).toHaveLength(2);
  });

  it('sends an emptying not confirmed again as well', () => {
    field.follow('Club');
    field.typed('');
    field.commit();
    field.connected();
    expect(sent).toEqual([
      { type: 'name_next_run', name: '' },
      { type: 'name_next_run', name: '' },
    ]);
    field.follow(null);
    field.connected();
    expect(sent).toHaveLength(2);
  });

  it('sends nothing again when connected with nothing waiting', () => {
    field.follow('Club');
    field.connected();
    field.typed('Club race');
    // Still typing: the pause sends it, not the connection.
    field.connected();
    expect(sent).toEqual([]);
    vi.advanceTimersByTime(RUN_NAME_DELAY_MS);
    expect(sent).toEqual([{ type: 'name_next_run', name: 'Club race' }]);
  });

  it('gives up a name not confirmed once another browser names the run', () => {
    field.follow('Club');
    field.typed('Final');
    field.commit();
    field.follow('Semi-final');
    expect(field.text).toBe('Semi-final');
    field.connected();
    expect(sent).toHaveLength(1);
  });

  it('sends the shared name back when typed again before the service confirmed another', () => {
    field.follow('Club');
    field.typed('Final');
    field.commit();
    field.typed('Club');
    field.commit();
    expect(sent).toEqual([
      { type: 'name_next_run', name: 'Final' },
      { type: 'name_next_run', name: 'Club' },
    ]);
  });
});
