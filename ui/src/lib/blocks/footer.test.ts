import { describe, expect, it } from 'vitest';
import type { LogEntry } from '../views/events';
import { footerEvent } from './footer';

const entry = (id: number): LogEntry => ({ id, at_ms: id * 1000, text: `event ${id}` });

describe('footerEvent', () => {
  it('is none for an empty log', () => {
    expect(footerEvent([], null)).toBeNull();
  });

  it('is the newest event that came since the foot was mounted', () => {
    expect(footerEvent([entry(2), entry(1)], null)).toEqual(entry(2));
    expect(footerEvent([entry(3), entry(2)], 2)).toEqual(entry(3));
  });

  it('is none for the event that was newest already when it was mounted', () => {
    // A winner screen or the slide show covered the view: the event it
    // showed before does not come again.
    expect(footerEvent([entry(2), entry(1)], 2)).toBeNull();
  });
});
