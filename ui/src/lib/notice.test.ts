import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { expireLater, fail, noticeOf, ok, shownFor, SUCCESS_SHOWN_MS } from './notice';

describe('notice', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('shows a success for four seconds and an error until the next one', () => {
    expect(SUCCESS_SHOWN_MS).toBe(4_000);
    expect(shownFor(ok('Gespeichert'))).toBe(4_000);
    expect(shownFor(fail('Kaputt'))).toBeNull();
  });

  it('lets a success expire after its time', () => {
    const expire = vi.fn();
    expireLater(ok('Gespeichert'), expire);
    vi.advanceTimersByTime(3_999);
    expect(expire).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(expire).toHaveBeenCalledTimes(1);
  });

  it('never lets an error or nothing expire', () => {
    const expire = vi.fn();
    expireLater(fail('Kaputt'), expire);
    expireLater(null, expire);
    vi.advanceTimersByTime(60_000);
    expect(expire).not.toHaveBeenCalled();
  });

  it('forgets the timer of a success replaced by the next notice', () => {
    const expire = vi.fn();
    const cancel = expireLater(ok('Gespeichert'), expire);
    vi.advanceTimersByTime(2_000);
    cancel();
    vi.advanceTimersByTime(10_000);
    expect(expire).not.toHaveBeenCalled();
  });

  it('shows a list page’s error before what its change did', () => {
    expect(noticeOf('Kaputt', '3 importiert')).toEqual(fail('Kaputt'));
    expect(noticeOf(null, '3 importiert')).toEqual(ok('3 importiert'));
    expect(noticeOf(null, null)).toBeNull();
  });
});
