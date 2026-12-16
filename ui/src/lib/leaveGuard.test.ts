import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  discardQuestion,
  guardLeaving,
  leaveQuestion,
  mayLeave,
  warnBeforeUnload,
  type LeaveQuestion,
} from './leaveGuard';

const question = (text: string): LeaveQuestion => ({
  text,
  confirm: 'leave',
  cancel: 'stay',
  danger: true,
});

const cleanups: (() => void)[] = [];
function guard(ask: () => LeaveQuestion | null, leave?: () => void) {
  const stop = guardLeaving({ question: ask, leave });
  cleanups.push(stop);
  return stop;
}

afterEach(() => {
  cleanups.splice(0).forEach((stop) => stop());
});

describe('leave guard', () => {
  it('lets go without a guard or a question', async () => {
    const ask = vi.fn(async () => false);
    expect(await mayLeave(ask)).toBe(true);
    guard(() => null);
    expect(await mayLeave(ask)).toBe(true);
    expect(ask).not.toHaveBeenCalled();
  });

  it('asks the first question and stays when the answer is no', async () => {
    guard(() => null);
    guard(() => question('first'));
    guard(() => question('second'));
    const ask = vi.fn(async () => false);
    expect(await mayLeave(ask)).toBe(false);
    expect(ask).toHaveBeenCalledWith(question('first'));
  });

  it('tells every guard once leaving is confirmed', async () => {
    const left = vi.fn();
    const other = vi.fn();
    guard(() => question('unsaved'), left);
    guard(() => null, other);
    expect(await mayLeave(async () => true)).toBe(true);
    expect(left).toHaveBeenCalledOnce();
    expect(other).toHaveBeenCalledOnce();
  });

  it('forgets a guard that ended', async () => {
    const stop = guard(() => question('unsaved'));
    expect(leaveQuestion()).not.toBeNull();
    stop();
    expect(leaveQuestion()).toBeNull();
  });

  it('stays while a question is already open', async () => {
    guard(() => question('unsaved'));
    let answer: (yes: boolean) => void = () => {};
    const first = mayLeave(() => new Promise((resolve) => (answer = resolve)));
    expect(await mayLeave(async () => true)).toBe(false);
    answer(true);
    expect(await first).toBe(true);
  });

  it('has the browser ask before unloading only with a question', () => {
    const event = { preventDefault: vi.fn(), returnValue: undefined as unknown };
    warnBeforeUnload(event as unknown as BeforeUnloadEvent);
    expect(event.preventDefault).not.toHaveBeenCalled();
    guard(() => question('unsaved'));
    warnBeforeUnload(event as unknown as BeforeUnloadEvent);
    expect(event.preventDefault).toHaveBeenCalledOnce();
    expect(event.returnValue).toBe('');
  });

  it('words the question before discarding', () => {
    expect(discardQuestion((key) => key)).toEqual({
      text: 'editor.discard_question',
      confirm: 'editor.discard',
      cancel: 'editor.keep_editing',
      danger: true,
    });
  });
});
