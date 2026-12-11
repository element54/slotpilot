import { describe, expect, it } from 'vitest';
import type { ApiToken } from './api';
import { authorizationHeader, curlExample, expiryChoices, tokenState } from './tokens';

const token: ApiToken = {
  id: 1,
  name: 'Timing board',
  role: 'race_control',
  created_at: '2026-12-11T10:00:00Z',
  created_by: 'Anna',
  last_used_at: null,
  expires_at: null,
  expired: false,
};

describe('API tokens', () => {
  it('last for good or a number of days the service takes', () => {
    expect(expiryChoices[0]).toBeNull();
    for (const days of expiryChoices.slice(1)) {
      expect(days).toBeGreaterThanOrEqual(1);
      expect(days).toBeLessThanOrEqual(3650);
    }
  });

  it('count until they expire', () => {
    expect(tokenState(token)).toBe('active');
    expect(tokenState({ ...token, expires_at: '2026-12-12T10:00:00Z', expired: true })).toBe(
      'expired',
    );
  });

  it('go as a bearer header', () => {
    expect(authorizationHeader('sp_abc')).toBe('Authorization: Bearer sp_abc');
    expect(curlExample('http://track.local:8080', 'sp_abc')).toBe(
      'curl -H "Authorization: Bearer sp_abc" http://track.local:8080/api/me',
    );
  });
});
