import { describe, expect, it } from 'vitest';
import { type AwakeEnv, keepAwake } from './keepAwake';

/** A browser to try `keepAwake` in. */
function fakeEnv(withLock: boolean, refuses = false) {
  const state = {
    shown: true,
    requests: 0,
    released: 0,
    videos: 0,
    videosStopped: 0,
    listener: null as (() => void) | null,
  };
  const env: AwakeEnv = {
    wakeLock: withLock
      ? {
          request: () => {
            state.requests++;
            return refuses
              ? Promise.reject(new Error('NotAllowedError'))
              : Promise.resolve({ release: async () => void state.released++ });
          },
        }
      : null,
    visible: () => state.shown,
    onVisibility: (listener) => {
      state.listener = listener;
      return () => (state.listener = null);
    },
    playVideo: () => {
      state.videos++;
      return () => void state.videosStopped++;
    },
  };
  return { env, state };
}

const settle = () => new Promise((done) => setTimeout(done, 0));

describe('keepAwake', () => {
  it('takes the wake lock, again when the page shows again, and lets it go', async () => {
    const { env, state } = fakeEnv(true);
    const stop = keepAwake(env);
    await settle();
    expect(state.requests).toBe(1);
    state.shown = false;
    state.listener?.();
    state.shown = true;
    state.listener?.();
    await settle();
    expect(state.requests).toBe(2);
    stop();
    await settle();
    expect(state.released).toBe(1);
    expect(state.listener).toBeNull();
    expect(state.videos).toBe(0);
  });

  it('plays the video without a wake lock', () => {
    const { env, state } = fakeEnv(false);
    const stop = keepAwake(env);
    expect(state.videos).toBe(1);
    stop();
    expect(state.videosStopped).toBe(1);
  });

  it('plays the video when the browser refuses the wake lock', async () => {
    const { env, state } = fakeEnv(true, true);
    const stop = keepAwake(env);
    await settle();
    expect(state.videos).toBe(1);
    stop();
    expect(state.videosStopped).toBe(1);
  });

  it('lets go of a lock that comes only after it was stopped', async () => {
    const { env, state } = fakeEnv(true);
    const stop = keepAwake(env);
    stop();
    await settle();
    expect(state.released).toBe(1);
  });
});
