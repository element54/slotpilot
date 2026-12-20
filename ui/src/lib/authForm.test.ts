import { describe, expect, it } from 'vitest';
import { ApiError } from './api';
import { retypePassword } from './authForm';

describe('retypePassword', () => {
  it('asks for the password again after any refused login', () => {
    expect(retypePassword('login', new ApiError('unauthorized'))).toBe(true);
    expect(retypePassword('login', new ApiError('too_many_attempts', 4))).toBe(true);
    expect(retypePassword('login', new ApiError('internal'))).toBe(true);
    expect(retypePassword('login', new Error('anything else'))).toBe(true);
  });

  it('keeps the password when the login did not reach the service', () => {
    expect(retypePassword('login', new ApiError('network'))).toBe(false);
  });

  it('keeps what was typed for the first administrator', () => {
    expect(retypePassword('setup', new ApiError('unauthorized'))).toBe(false);
    expect(retypePassword('setup', new ApiError('network'))).toBe(false);
  });
});
