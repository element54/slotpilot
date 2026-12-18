/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { answerProbe, displayName } from './probe';
import { MAX_LANES } from './profiles';
import { viewEntries } from './views/directory';
import type { ClientMessage } from './protocol';

describe('displayName', () => {
  it('names race control, and views by their ids and lanes from 1', () => {
    expect(displayName(null, null)).toBe('control');
    expect(displayName('slotpilot-tv', null)).toBe('slotpilot-tv');
    expect(displayName('slotpilot-tower', [0, 2])).toBe('slotpilot-tower 1,3');
  });

  it('keeps the names of the built-in views within what the service keeps of one', () => {
    // The service keeps a display's name up to 128 characters
    // (`MAX_DISPLAY_NAME` in crates/slotpilot-server/src/latency.rs); longer
    // ones are cut, and two displays might then share a name.
    const latency = readFileSync(
      new URL('../../../crates/slotpilot-server/src/latency.rs', import.meta.url),
      'utf8',
    );
    const MAX_DISPLAY_NAME = Number(/const MAX_DISPLAY_NAME: usize = (\d+);/.exec(latency)?.[1]);
    expect(MAX_DISPLAY_NAME).toBe(128);
    const lanes = Array.from({ length: MAX_LANES }, (_, lane) => lane);
    const all = viewEntries().flatMap((entry) =>
      lanes.map((left) =>
        displayName(
          entry.id,
          lanes.filter((lane) => lane !== left),
        ),
      ),
    );
    const longest = Math.max(...all.map((name) => name.length));
    expect(longest).toBe('slotpilot-columns 2,3,4,5,6,7,8,9,10,11,12,13,14,15,16'.length);
    expect(longest).toBeLessThanOrEqual(MAX_DISPLAY_NAME);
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
