import { describe, expect, it } from 'vitest';
import { isLoopbackHost, linkBase } from './displayAddress';

describe('isLoopbackHost', () => {
  it('knows the names of this machine', () => {
    for (const host of ['localhost', 'LOCALHOST', 'app.localhost', '127.0.0.1', '127.1.2.3']) {
      expect(isLoopbackHost(host), host).toBe(true);
    }
    expect(isLoopbackHost('[::1]')).toBe(true);
    expect(isLoopbackHost('::1')).toBe(true);
  });

  it('takes any other address as one phones may reach', () => {
    for (const host of ['192.168.1.20', 'slotpilot.local', '[fe80::1]', '10.127.0.1', '']) {
      expect(isLoopbackHost(host), host).toBe(false);
    }
  });
});

describe('linkBase', () => {
  const local = { origin: 'http://localhost:8080', hostname: 'localhost' };
  const lan = { origin: 'http://192.168.1.20:8080', hostname: '192.168.1.20' };
  const fixed = { address: 'http://slotpilot.local:8080', source: 'fixed' as const };
  const automatic = { address: 'http://192.168.1.20:8080', source: 'automatic' as const };
  const none = { address: null, source: 'automatic' as const, reason: 'local_only' as const };

  it('always takes a fixed address', () => {
    expect(linkBase(local, fixed)).toEqual({ kind: 'fixed', origin: fixed.address });
    expect(linkBase(lan, fixed)).toEqual({ kind: 'fixed', origin: fixed.address });
  });

  it('takes the address worked out on the service machine only', () => {
    expect(linkBase(local, automatic)).toEqual({ kind: 'automatic', origin: automatic.address });
    const other = { origin: 'http://10.0.0.5:8080', hostname: '10.0.0.5' };
    expect(linkBase(other, automatic)).toEqual({ kind: 'page', origin: other.origin });
  });

  it('says why phones cannot reach a page on this machine', () => {
    expect(linkBase(local, none)).toEqual({
      kind: 'unreachable',
      origin: local.origin,
      reason: 'local_only',
    });
    expect(linkBase(lan, none)).toEqual({ kind: 'page', origin: lan.origin });
  });

  it("keeps the page's own address while the address is not known", () => {
    expect(linkBase(local, null)).toEqual({ kind: 'page', origin: local.origin });
  });
});
