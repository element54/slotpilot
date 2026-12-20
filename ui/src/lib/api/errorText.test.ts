import { describe, expect, it } from 'vitest';
import { translate } from '../i18n';
import { apiErrorText, failureText, loginMayHaveChanged } from './errorText';
import { ApiError } from './errors';
import { fakeApi, refusal } from './testApi';

describe('Api', () => {
  it('explains the allowed session lifetime', () => {
    const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('en', key, params);
    expect(apiErrorText(new ApiError('invalid_lifetime'), t)).toBe(
      'A login must last from 1 to 720 hours.',
    );
  });
});

describe('apiErrorText', () => {
  it('explains the error in the language, with its details', () => {
    const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('en', key, params);
    expect(apiErrorText(new ApiError('too_many_attempts', 4), t)).toBe(
      'Too many failed attempts. Try again in 4 s.',
    );
    expect(apiErrorText(new ApiError('password_too_short'), t)).toBe(
      'The password needs at least 8 characters.',
    );
    expect(apiErrorText(new Error('boom'), t)).toBe('Something went wrong in the service.');
  });

  it('says which rule a refused profile breaks, as the service has it', async () => {
    const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('en', key, params);
    const { api } = fakeApi(() =>
      refusal(400, 'invalid_profile', { detail: 'laps must be at least 1' }),
    );
    const error = await api.updateRace('club', {} as never).catch((e: unknown) => e);
    expect(apiErrorText(error, t)).toBe(
      'The profile is invalid. The service says: laps must be at least 1',
    );
    expect(apiErrorText(new ApiError('invalid_profile'), t)).toBe('The profile is invalid.');
  });
});

describe('failureText', () => {
  const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate('en', key, params);

  it('explains the failure', () => {
    let asked = 0;
    expect(failureText(new ApiError('unknown_result'), t, () => asked++)).toBe(
      apiErrorText(new ApiError('unknown_result'), t),
    );
    expect(asked).toBe(0);
  });

  it('asks to check the login when it is no longer valid', () => {
    let asked = 0;
    failureText(new ApiError('unauthorized'), t, () => asked++);
    expect(asked).toBe(1);
  });

  it('asks to check the login when a right is refused', () => {
    // Another administrator may have lowered the role: the menu and the
    // page follow it once the login is read again.
    let asked = 0;
    failureText(new ApiError('forbidden'), t, () => asked++);
    expect(asked).toBe(1);
    expect(loginMayHaveChanged(new ApiError('forbidden'))).toBe(true);
    expect(loginMayHaveChanged(new ApiError('unauthorized'))).toBe(true);
    expect(loginMayHaveChanged(new ApiError('unknown_result'))).toBe(false);
    expect(loginMayHaveChanged(new Error('offline'))).toBe(false);
  });
});
