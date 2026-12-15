import { describe, expect, it } from 'vitest';
import { ApiError, type Me } from './api';
import { needsSetup } from './setup';

describe('needsSetup', () => {
  it('holds while no user exists', async () => {
    expect(await needsSetup(async (): Promise<Me> => ({ state: 'setup' }))).toBe(true);
  });

  it('is over once a user exists, logged in or not', async () => {
    expect(
      await needsSetup(async (): Promise<Me> => ({
        state: 'logged_out',
        open_race_control: false,
      })),
    ).toBe(false);
    expect(
      await needsSetup(async (): Promise<Me> => ({
        state: 'logged_in',
        user: { id: 1, name: 'ada', role: 'admin' } as never,
      })),
    ).toBe(false);
  });

  it('lets the app open when the service does not answer', async () => {
    expect(
      await needsSetup(async () => {
        throw new ApiError('network');
      }),
    ).toBe(false);
  });
});
