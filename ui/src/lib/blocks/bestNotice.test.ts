import { describe, expect, it } from 'vitest';
import type { Announcement } from '../protocol';
import { heardNotice, NOTICE_SHOWN_MS, noticeShows } from './bestNotice';

const event = (kind: string, lane = 0, time_ms = 4_800) =>
  ({ kind, lane, time_ms }) as unknown as Announcement;

describe('the block best-notice', () => {
  it('notices a track record and a fastest lap', () => {
    expect(heardNotice(null, event('fastest_lap', 1, 4_900), 100, {})).toEqual({
      kind: 'fastest_lap',
      lane: 1,
      ms: 4_900,
      at: 100,
    });
    expect(heardNotice(null, event('track_record'), 100, {})?.kind).toBe('track_record');
  });

  it('notices personal bests only when wished', () => {
    expect(heardNotice(null, event('personal_best'), 100, {})).toBeNull();
    expect(heardNotice(null, event('personal_best'), 100, { personal: true })?.kind).toBe(
      'personal_best',
    );
  });

  it('ignores other race events', () => {
    const shown = heardNotice(null, event('fastest_lap'), 100, {});
    expect(heardNotice(shown, event('lap_completed'), 200, {})).toBe(shown);
  });

  it('keeps a greater notice still shown, a newer equal or greater one takes its place', () => {
    const record = heardNotice(null, event('track_record', 0), 100, { personal: true });
    expect(heardNotice(record, event('fastest_lap', 0), 200, {})).toBe(record);
    expect(heardNotice(record, event('track_record', 1), 200, {})?.lane).toBe(1);
    const later = 100 + NOTICE_SHOWN_MS;
    expect(heardNotice(record, event('fastest_lap', 0), later, {})?.kind).toBe('fastest_lap');
  });

  it('shows a notice for a while', () => {
    const notice = heardNotice(null, event('fastest_lap'), 100, {});
    expect(noticeShows(notice, 100 + NOTICE_SHOWN_MS - 1)).toBe(true);
    expect(noticeShows(notice, 100 + NOTICE_SHOWN_MS)).toBe(false);
    expect(noticeShows(null, 0)).toBe(false);
  });
});
