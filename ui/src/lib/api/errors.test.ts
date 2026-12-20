import { describe, expect, it } from 'vitest';
import { ERRORS_URL, problemCode } from './errors';

describe('problemCode', () => {
  it('takes the code after the address of the errors page', () => {
    expect(problemCode({ type: `${ERRORS_URL}#too_many_attempts` })).toBe('too_many_attempts');
    expect(problemCode({ type: `${ERRORS_URL}#internal` })).toBe('internal');
  });

  it('reads a foreign, unknown or missing type as internal', () => {
    for (const body of [
      { type: 'https://example.com/problems#not_found' },
      { type: `${ERRORS_URL}#no_such_code` },
      { type: ERRORS_URL },
      { type: 'about:blank' },
      { type: 4 },
      { error: 'not_found' },
      {},
      null,
      'not_found',
    ]) {
      expect(problemCode(body), JSON.stringify(body)).toBe('internal');
    }
  });
});
