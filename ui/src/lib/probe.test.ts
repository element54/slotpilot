import { describe, expect, it } from 'vitest';
import { answerProbe, displayName } from './probe';
import type { ClientMessage } from './protocol';

describe('displayName', () => {
  it('names race control, and views by design and lanes from 1', () => {
    expect(displayName(null, null)).toBe('control');
    expect(displayName('tv', null)).toBe('tv');
    expect(displayName('tower', [0, 2])).toBe('tower 1,3');
  });
});

describe('answerProbe', () => {
  it('answers once the snapshot is drawn, naming the display', () => {
    const sent: ClientMessage[] = [];
    let drawn: (() => void) | null = null;
    answerProbe(
      7,
      'tv',
      (message) => sent.push(message),
      (then) => (drawn = then),
    );
    expect(sent).toEqual([]);
    drawn!();
    expect(sent).toEqual([{ type: 'probe_ack', id: 7, display: 'tv' }]);
  });

  it('stays silent where nothing is shown', () => {
    const sent: ClientMessage[] = [];
    answerProbe(
      7,
      null,
      (message) => sent.push(message),
      (then) => then(),
    );
    expect(sent).toEqual([]);
  });
});
